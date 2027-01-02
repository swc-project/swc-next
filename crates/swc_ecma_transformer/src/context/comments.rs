use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{Ast, Span};

/// Deferred comment attachment changes for one traversal. The flat AST comment
/// list already stores each comment once, so inheritance retains child comments
/// and moves parent attachments without creating duplicate comment records.
#[derive(Default)]
pub(crate) struct CommentState {
    leading: Vec<(u32, u32)>,
}

impl CommentState {
    pub(crate) fn inherit(&mut self, child: Span, parent: Span) {
        if parent.start != child.start {
            self.leading.push((parent.start, child.start));
        }
    }

    pub(crate) fn flush(&mut self, ast: &mut Ast<'_>) {
        if self.leading.is_empty() {
            return;
        }
        let mut targets = FxHashMap::default();
        // A replacement may itself be replaced. Resolve the last move first
        // so an attachment can follow the whole chain in one table lookup.
        for (source, target) in self.leading.drain(..).rev() {
            let target = targets.get(&target).copied().unwrap_or(target);
            targets.insert(source, target);
        }
        ast.retarget_comments(|attached_to| targets.get(&attached_to).copied());
    }
}
