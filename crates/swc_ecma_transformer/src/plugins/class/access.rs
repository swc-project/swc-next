use super::binding::index;
use crate::context::{BoundIdentifier, TransformCtx};
use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_ecma_ast::{Argument, DUMMY_SP, MemberExpression, NodeId, NodeKindData, PropertyKey};

struct Access {
    state: BoundIdentifier,
    slot: usize,
    call: bool,
}

impl Access {
    fn apply(self, member: MemberExpression, ctx: &mut TransformCtx<'_, '_>) {
        let receiver = member.object(ctx.ast);
        let slot = index(self.slot, ctx);
        let state = self.state.read(ctx);
        let callee = ctx.member(state, "ref");
        let reference = ctx.call(callee, [slot, receiver].map(Argument::Expr));
        let name = ctx.ast.add_utf8(if self.call { "method" } else { "value" });
        let id = ctx.add_node(|ast| ast.identifier_name(DUMMY_SP, name));
        member.set_property(ctx.ast, PropertyKey::IdentifierName(id));
        member.set_object(ctx.ast, reference);
        member.set_computed(ctx.ast, false);
    }
}

#[derive(Default)]
pub(crate) struct PrivateAccess {
    pending: FxHashMap<NodeId, Access>,
    chains: FxHashSet<NodeId>,
}

impl PrivateAccess {
    pub(super) fn member(
        &mut self,
        member: MemberExpression,
        state: BoundIdentifier,
        slot: usize,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        let mut current = member.node_id();
        let mut call = false;
        let mut chain = None;
        for parent in ctx.ancestors().skip(1) {
            match ctx.ast.kind_data(parent) {
                NodeKindData::CallExpression(node) if node.callee(ctx.ast).node_id() == current => {
                    call |= chain.is_some() || current == member.node_id();
                }
                NodeKindData::TaggedTemplateExpression(tag)
                    if tag.tag(ctx.ast).node_id() == current =>
                {
                    call |= chain.is_some() || current == member.node_id();
                    break;
                }
                NodeKindData::MemberExpression(node)
                    if node.object(ctx.ast).node_id() == current => {}
                NodeKindData::ChainExpression(_) => {
                    chain = Some(parent);
                    if current != member.node_id() {
                        break;
                    }
                }
                NodeKindData::ParenthesizedExpression(_) => {}
                _ => break,
            }
            current = parent;
        }
        let access = Access { state, slot, call };
        if let Some(chain) = chain {
            // The chain owns the short circuit. Replacing its receiver
            // prematurely would evaluate private access even on null.
            self.chains.insert(chain);
            self.pending.insert(member.node_id(), access);
        } else {
            access.apply(member, ctx);
        }
    }

    pub fn needs_chain(&mut self, id: NodeId) -> bool {
        self.chains.remove(&id)
    }

    pub fn complete(&mut self, member: MemberExpression, ctx: &mut TransformCtx<'_, '_>) {
        if let Some(access) = self.pending.remove(&member.node_id()) {
            access.apply(member, ctx);
        }
    }
}
