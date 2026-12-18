use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Ast, AstCtx, CommentPosition, DUMMY_SP, NodeKindData, SetSpan, Visit, VisitWith,
};

// A declaration or temporary generated ahead of a moved expression can share
// its start offset. Don't let it consume the expression's leading comment.
pub(super) fn preserve_anchors(ctx: &mut AstCtx) {
    ctx.with_mut(|ast| {
        let pending: FxHashMap<_, _> = ast
            .comments()
            .iter()
            .filter(|c| c.position == CommentPosition::Leading)
            .map(|c| (c.attached_to, Vec::new()))
            .collect();
        if pending.is_empty() {
            return;
        }
        let mut finder = Anchors {
            ast,
            pending,
            clear: Vec::new(),
        };
        ast.root_program().visit_with(&mut finder);
        for node in finder.clear {
            node.set_span(ast, DUMMY_SP)
        }
    });
}
struct Anchors<'s, 'a, B> {
    ast: &'s Ast<'a, B>,
    pending: FxHashMap<u32, Vec<NodeKindData<B>>>,
    clear: Vec<NodeKindData<B>>,
}
impl<'a, B> Visit<'a, B> for Anchors<'_, 'a, B> {
    fn ast(&self) -> &Ast<'a, B> {
        self.ast
    }
    fn enter_node(&mut self, node: NodeKindData<B>) {
        let span = self.ast.span(node.node_id());
        if span.is_dummy() {
            return;
        }
        if let std::collections::hash_map::Entry::Occupied(mut e) = self.pending.entry(span.start) {
            if matches!(
                node,
                NodeKindData::CallExpression(_)
                    | NodeKindData::NewExpression(_)
                    | NodeKindData::JsxElement(_)
                    | NodeKindData::JsxFragment(_)
            ) {
                self.clear.append(&mut e.remove());
            } else if !matches!(node, NodeKindData::Program(_)) {
                e.get_mut().push(node)
            }
        }
    }
}
