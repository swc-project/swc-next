//! Prepare parsed trees before semantic analysis so bindings describe the
//! same nodes that lowering will visit.

mod syntax;

use rustc_hash::FxHashSet;
use swc_next_ecma_ast::{Ast, AstCtx, NodeId, NodeKind, NodeKindData, SequenceExpression};

use crate::{FeatureSet, TransformerOptions, context::CommentState};
pub(crate) use syntax::Syntax;

/// Read the complete input before binding, including files that need
/// TypeScript or JSX lowering regardless of their JavaScript features.
pub(crate) fn prepare(
    ast: &mut AstCtx<'_>,
    options: &TransformerOptions,
    lowering: FeatureSet,
    convert_modules: bool,
) -> Syntax {
    let collect = lowering != FeatureSet::empty()
        || options.decorators.is_some()
        || options.typescript.is_some()
        || options.jsx.is_some()
        || convert_modules;
    let mut state = State::default();
    // SAFETY: All handles come from this unbound AST. Only the wrapper
    // replacements below change node kinds, before any bindings exist.
    let ast = unsafe { ast.ast_mut() };
    // Read the contiguous kind column until a row needs its typed handle.
    // End the slice borrow before editing that row.
    let mut visit = State::VISIT;
    visit[NodeKind::TsNonNullExpression as usize] = options.typescript.is_some();
    let mut start = 0;
    loop {
        let kinds = &ast.node_kinds().raw[start..];
        let next = if collect {
            kinds.iter().position(|&kind| visit[kind as usize])
        } else {
            next_expression(kinds)
        };
        let Some(offset) = next else { break };
        let index = start + offset;
        let node = ast.kind_data(NodeId::from_usize(index));
        state.record(ast, node, lowering, &mut visit[node.kind() as usize]);
        start = index + 1;
    }
    state.finish(ast)
}

#[derive(Default)]
struct State {
    syntax: Syntax,
    comments: CommentState,
    /// Outermost sequences that contain another sequence.
    nested: FxHashSet<NodeId>,
}

impl State {
    fn unwrap(&mut self, ast: &mut Ast<'_>, outer: NodeId, inner: NodeId) {
        // The parser appends wrappers after their children. Even ((x!)!)
        // needs just one copy per wrapper.
        debug_assert!(inner < outer);
        if !ast.comments().is_empty() {
            self.comments.inherit(ast.span(inner), ast.span(outer));
        }
        if !self.nested.is_empty() && self.nested.remove(&inner) {
            self.nested.insert(outer);
        }
        // SAFETY: Expr edges accept the child. A non-null assertion can
        // also be a SimpleAssignmentTarget. The parser only accepts it there
        // if its operand is a simple target after unwrapping parentheses.
        // Keep only NodeIds across replacements, never old concrete handles.
        unsafe { ast.set_data(outer, inner) };
    }

    fn sequence(&mut self, ast: &mut Ast<'_>, seq: SequenceExpression) {
        let members = seq.expressions(ast);
        if members.len() == 1 {
            let member = members.get_node(ast, 0).unwrap();
            self.unwrap(ast, seq.node_id(), member.node_id());
            return;
        }

        // For a, (b, (c, d)) defer copying until we know the outermost
        // sequence. Building [b, c, d] first would copy the suffix twice.
        let mut nested = false;
        for slot in members.iter() {
            let member = ast.get_node_in_sub_range(slot);
            if member.is_sequence_expression(ast) {
                self.nested.remove(&member.node_id());
                nested = true;
            }
        }
        if nested {
            self.nested.insert(seq.node_id());
        }
    }

    fn finish(mut self, ast: &mut Ast<'_>) -> Syntax {
        for id in self.nested {
            let NodeKindData::SequenceExpression(seq) = ast.kind_data(id) else {
                unreachable!("only nested sequences are queued")
            };
            flatten(seq, ast, &mut self.comments);
        }
        self.comments.flush(ast);
        self.syntax
    }
}

fn next_expression(kinds: &[NodeKind]) -> Option<usize> {
    const { assert!(size_of::<NodeKind>() == 1) };
    // SAFETY: NodeKind is repr(u8). The slice borrow ends before we
    // overwrite the matching row.
    let bytes = unsafe { std::slice::from_raw_parts(kinds.as_ptr().cast(), kinds.len()) };
    memchr::memchr2(
        NodeKind::ParenthesizedExpression as u8,
        NodeKind::SequenceExpression as u8,
        bytes,
    )
}

/// Descend only through nested sequences. Flat sequences keep their storage.
fn flatten(seq: SequenceExpression, ast: &mut Ast<'_>, comments: &mut CommentState) {
    let members = seq.expressions(ast);
    let mut stack = vec![members];
    let mut flat = Vec::with_capacity(members.len());
    while let Some(list) = stack.last_mut() {
        if list.is_empty() {
            stack.pop();
            continue;
        }
        let item = ast.get_node_in_sub_range(list.remove_first());
        if let Some(inner) = item.as_sequence_expression(ast) {
            let children = inner.expressions(ast);
            if !ast.comments().is_empty()
                && let Some(first) = children.get_node(ast, 0)
            {
                comments.inherit(ast.span(first.node_id()), ast.span(item.node_id()));
            }
            stack.push(children);
        } else {
            flat.push(item);
        }
    }
    let expressions = ast.add_sub_range(flat);
    seq.set_expressions(ast, expressions);
}
