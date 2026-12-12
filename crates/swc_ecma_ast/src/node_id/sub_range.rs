use std::marker::PhantomData;

use crate::{
    Ast, ExtraDataId, ExtraDataUnit,
    brand::Brand,
    node_id::{AstNode, NodeId},
};

use super::sealed::{AstNode as SealedAstNode, SubRangeNode as SealedSubRangeNode};

/// Internal dispatch for node and optional-node entries in extra-data lists.
///
/// Implementations are restricted to nodes and optional nodes in this crate.
/// This trait is not re-exported from the AST crate.
pub trait SubRangeNode<B = Brand<'static>>: Sized + SealedSubRangeNode {
    const ALLOWS_NONE: bool;

    fn into_raw_node_id(self) -> u32;

    /// # Safety
    /// `raw` must have been stored for `Self` in the same AST.
    unsafe fn from_raw_node_id(raw: u32) -> Self;
}

impl<T: SealedAstNode> SealedSubRangeNode for T {}

impl<B, T: AstNode<B>> SubRangeNode<B> for T {
    const ALLOWS_NONE: bool = false;

    #[inline]
    fn into_raw_node_id(self) -> u32 {
        self.node_id().raw()
    }

    #[inline]
    unsafe fn from_raw_node_id(raw: u32) -> Self {
        unsafe { T::from_node_id_unchecked(NodeId::new(raw)) }
    }
}

impl<T: SealedAstNode> SealedSubRangeNode for Option<T> {}

impl<B, T: AstNode<B>> SubRangeNode<B> for Option<T> {
    const ALLOWS_NONE: bool = true;

    #[inline]
    fn into_raw_node_id(self) -> u32 {
        self.map_or(u32::MAX, |node| node.node_id().raw())
    }

    #[inline]
    unsafe fn from_raw_node_id(raw: u32) -> Self {
        (raw != u32::MAX).then(|| unsafe { T::from_node_id_unchecked(NodeId::new(raw)) })
    }
}

/// A typed range of values in the AST extra-data arena.
///
/// Because AST node types `T` carry an invariant brand `'id`, `SubRange<T>` is
/// automatically invariant in `'id` without an extra lifetime parameter.
#[repr(C)]
#[derive(Debug, Hash)]
pub struct SubRange<T> {
    pub(crate) start: ExtraDataId,
    pub(crate) end: ExtraDataId,
    _phantom: PhantomData<T>,
}

impl<T> Clone for SubRange<T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for SubRange<T> {}

impl<T> SubRange<T> {
    #[inline]
    pub(crate) fn new(start: ExtraDataId, end: ExtraDataId) -> Self {
        Self {
            start,
            end,
            _phantom: PhantomData,
        }
    }

    #[inline]
    pub(crate) fn rebrand<U>(self) -> SubRange<U> {
        SubRange {
            start: self.start,
            end: self.end,
            _phantom: PhantomData,
        }
    }

    #[inline]
    pub fn empty() -> Self {
        Self {
            start: ExtraDataId::from_raw(0),
            end: ExtraDataId::from_raw(0),
            _phantom: PhantomData,
        }
    }

    #[inline]
    pub fn len(self) -> usize {
        self.end.index() - self.start.index()
    }

    #[inline]
    pub fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// Similar to `Vec::remove(0)`.
    #[inline]
    pub fn remove_first(&mut self) -> NodeExtraDataId<T> {
        assert!(!self.is_empty());
        let start = self.start;
        self.start = ExtraDataId::from_usize_unchecked(start.index() + 1);
        NodeExtraDataId {
            inner: start,
            _phantom: PhantomData,
        }
    }

    #[inline]
    pub fn get(self, index: usize) -> Option<NodeExtraDataId<T>> {
        if index < self.len() {
            let id = ExtraDataId::from_usize_unchecked(self.start.index() + index);
            return Some(NodeExtraDataId {
                inner: id,
                _phantom: PhantomData,
            });
        }
        None
    }

    #[inline]
    pub fn first(self) -> Option<NodeExtraDataId<T>> {
        if self.is_empty() {
            return None;
        }

        Some(NodeExtraDataId {
            inner: self.start,
            _phantom: PhantomData,
        })
    }

    #[inline]
    pub fn last(self) -> Option<NodeExtraDataId<T>> {
        if self.is_empty() {
            return None;
        }

        Some(NodeExtraDataId {
            inner: ExtraDataId::from_usize_unchecked(self.end.index() - 1),
            _phantom: PhantomData,
        })
    }

    #[inline]
    pub fn iter(self) -> SubRangeIterator<T> {
        SubRangeIterator {
            cur: self.start,
            end: self.end,
            _phantom: PhantomData,
        }
    }

    #[inline]
    pub fn split_off(&mut self, at: usize) -> Self {
        if at > self.len() {
            panic!(
                "Split point {} is larger than the length {}",
                at,
                self.len()
            );
        }

        let at = ExtraDataId::from_usize_unchecked(self.start.index() + at);
        let original_end = self.end;
        self.end = at;
        Self {
            start: at,
            end: original_end,
            _phantom: PhantomData,
        }
    }
}

impl<T> SubRange<T> {
    #[inline]
    pub fn replace_slot<'a, B>(self, ast: &mut Ast<'a, B>, at: NodeExtraDataId<T>, new: T)
    where
        T: SubRangeNode<B>,
    {
        // SAFETY: A typed sub-range index identifies a slot assigned to `T`.
        unsafe {
            *ast.extra_data.get_unchecked_mut(at.inner) =
                ExtraDataUnit::from_raw_node_id(new.into_raw_node_id());
        };
    }

    #[inline]
    pub fn get_node<'a, B>(self, ast: &Ast<'a, B>, index: usize) -> Option<T>
    where
        T: SubRangeNode<B>,
    {
        self.get(index).map(|id| ast.get_node_in_sub_range(id))
    }
}

pub struct SubRangeIterator<T> {
    cur: ExtraDataId,
    end: ExtraDataId,
    _phantom: PhantomData<T>,
}

impl<T> Clone for SubRangeIterator<T> {
    #[inline]
    fn clone(&self) -> Self {
        Self {
            cur: self.cur,
            end: self.end,
            _phantom: PhantomData,
        }
    }
}

impl<T> Iterator for SubRangeIterator<T> {
    type Item = NodeExtraDataId<T>;

    #[inline]
    fn next(&mut self) -> Option<Self::Item> {
        if self.cur == self.end {
            return None;
        }

        let next = self.cur;
        debug_assert!(next < self.end);

        self.cur = ExtraDataId::from_usize_unchecked(self.cur.index().wrapping_add(1));
        debug_assert!(self.cur <= self.end);

        Some(NodeExtraDataId {
            inner: next,
            _phantom: PhantomData,
        })
    }

    #[inline]
    fn size_hint(&self) -> (usize, Option<usize>) {
        let len = self.end.index() - self.cur.index();
        (len, Some(len))
    }
}

impl<T> ExactSizeIterator for SubRangeIterator<T> {}

impl<T> DoubleEndedIterator for SubRangeIterator<T> {
    #[inline]
    fn next_back(&mut self) -> Option<Self::Item> {
        if self.cur == self.end {
            return None;
        }

        self.end = ExtraDataId::from_usize_unchecked(self.end.index().wrapping_sub(1));
        debug_assert!(self.cur <= self.end);

        let next = self.end;
        debug_assert!(next >= self.cur);

        Some(NodeExtraDataId {
            inner: next,
            _phantom: PhantomData,
        })
    }
}

/// A typed index for a value inside a [`SubRange`].
#[derive(Debug)]
pub struct NodeExtraDataId<T> {
    inner: ExtraDataId,
    _phantom: PhantomData<T>,
}

impl<T> Clone for NodeExtraDataId<T> {
    #[inline]
    fn clone(&self) -> Self {
        *self
    }
}

impl<T> Copy for NodeExtraDataId<T> {}

impl<'a, B> Ast<'a, B> {
    #[inline]
    pub fn get_node_in_sub_range<T: SubRangeNode<B>>(&self, id: NodeExtraDataId<T>) -> T {
        // SAFETY: A typed sub-range index identifies a slot containing `T`.
        unsafe { T::from_raw_node_id(self.extra_data.get_unchecked(id.inner).optional_node_id) }
    }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;

    use crate::{AstCtx, AstNode, CloneIn, GetSpan, Span};

    #[test]
    fn node_lists() {
        let allocator = Allocator::new();
        let mut context = AstCtx::new("", &allocator);
        // SAFETY: Every handle below is created and used within this AST.
        let ast = unsafe { context.ast_mut() };
        let first = ast.stmt_empty_statement(Span::new(0, 0));
        let second = ast.stmt_empty_statement(Span::new(0, 0));

        assert!(
            ast.add_sub_range(std::iter::empty::<crate::Stmt>())
                .is_empty()
        );

        let nodes = ast.add_sub_range([first]);
        assert_eq!(
            ast.get_node_in_sub_range(nodes.first().unwrap()).node_id(),
            first.node_id()
        );
        nodes.replace_slot(ast, nodes.first().unwrap(), second);
        assert_eq!(nodes.get_node(ast, 0).unwrap().node_id(), second.node_id());

        let nodes = ast.add_sub_range([Some(first), None]);
        assert_eq!(
            ast.get_node_in_sub_range(nodes.first().unwrap())
                .map(AstNode::node_id),
            Some(first.node_id())
        );
        assert!(ast.get_node_in_sub_range(nodes.last().unwrap()).is_none());
        nodes.replace_slot(ast, nodes.last().unwrap(), Some(second));
        assert_eq!(
            nodes.get_node(ast, 1).unwrap().map(AstNode::node_id),
            Some(second.node_id())
        );
        nodes.replace_slot(ast, nodes.first().unwrap(), None);
        assert!(nodes.get_node(ast, 0).unwrap().is_none());

        let empty = unsafe { ast.add_sub_range_from_raw_ids::<crate::Stmt>(&[]) };
        assert!(empty.is_empty());

        let third = ast.stmt_empty_statement(Span::new(1, 1));
        let fourth = ast.stmt_empty_statement(Span::new(2, 2));
        let fifth = ast.stmt_empty_statement(Span::new(3, 3));
        let small_ids = [first.node_id(), second.node_id(), third.node_id()];
        let small = unsafe { ast.add_sub_range_from_raw_ids::<crate::Stmt>(&small_ids) };
        assert_eq!(small.len(), 3);
        assert_eq!(small.get_node(ast, 0).unwrap().node_id(), first.node_id());
        assert_eq!(small.get_node(ast, 1).unwrap().node_id(), second.node_id());
        assert_eq!(small.get_node(ast, 2).unwrap().node_id(), third.node_id());

        let large_ids = [
            first.node_id(),
            second.node_id(),
            third.node_id(),
            fourth.node_id(),
            fifth.node_id(),
        ];
        let large = unsafe { ast.add_sub_range_from_raw_ids::<crate::Stmt>(&large_ids) };
        assert_eq!(large.len(), 5);
        for (i, expected) in large_ids.iter().enumerate() {
            assert_eq!(large.get_node(ast, i).unwrap().node_id(), *expected);
        }

        let none = crate::NodeId::from_raw_unchecked(u32::MAX);
        let opt_small_ids = [first.node_id(), none, second.node_id()];
        let opt_small =
            unsafe { ast.add_sub_range_from_raw_ids::<Option<crate::Stmt>>(&opt_small_ids) };
        assert_eq!(
            opt_small.get_node(ast, 0).unwrap().map(AstNode::node_id),
            Some(first.node_id())
        );
        assert!(opt_small.get_node(ast, 1).unwrap().is_none());
        assert_eq!(
            opt_small.get_node(ast, 2).unwrap().map(AstNode::node_id),
            Some(second.node_id())
        );

        let opt_large_ids = [
            none,
            first.node_id(),
            none,
            second.node_id(),
            third.node_id(),
        ];
        let opt_large =
            unsafe { ast.add_sub_range_from_raw_ids::<Option<crate::Stmt>>(&opt_large_ids) };
        assert!(opt_large.get_node(ast, 0).unwrap().is_none());
        assert_eq!(
            opt_large.get_node(ast, 1).unwrap().map(AstNode::node_id),
            Some(first.node_id())
        );
        assert!(opt_large.get_node(ast, 2).unwrap().is_none());
        assert_eq!(
            opt_large.get_node(ast, 3).unwrap().map(AstNode::node_id),
            Some(second.node_id())
        );
        assert_eq!(
            opt_large.get_node(ast, 4).unwrap().map(AstNode::node_id),
            Some(third.node_id())
        );

        let extra_stmts: Vec<_> = (0u32..20)
            .map(|i| ast.stmt_empty_statement(Span::new(i, i + 1)))
            .collect();
        let mut cursor = extra_stmts.iter().copied();
        let unhinted = ast.add_sub_range(std::iter::from_fn(|| cursor.next()));
        assert_eq!(unhinted.len(), 20);
        for (i, expected) in extra_stmts.iter().enumerate() {
            assert_eq!(
                unhinted.get_node(ast, i).unwrap().node_id(),
                expected.node_id()
            );
        }

        let cloned_empty = empty.clone_in(ast);
        assert!(cloned_empty.is_empty());

        let cloned_small = small.clone_in(ast);
        assert_eq!(cloned_small.len(), small.len());
        for i in 0..small.len() {
            let orig = small.get_node(ast, i).unwrap();
            let copy = cloned_small.get_node(ast, i).unwrap();
            assert_ne!(copy.node_id(), orig.node_id());
            assert_eq!(copy.span(ast), orig.span(ast));
        }

        let cloned_large = unhinted.clone_in(ast);
        assert_eq!(cloned_large.len(), unhinted.len());
        for i in 0..unhinted.len() {
            let orig = unhinted.get_node(ast, i).unwrap();
            let copy = cloned_large.get_node(ast, i).unwrap();
            assert_ne!(copy.node_id(), orig.node_id());
            assert_eq!(copy.span(ast), orig.span(ast));
        }
    }
}
