//! Moving an async body under a generator changes the meaning of lexical
//! expressions. Read them through arrows in the original environment. Delayed
//! reads also keep this uninitialized until a derived constructor calls super.
use swc_next_ecma_ast::{
    Argument, AssignmentOperator, AssignmentTarget, DUMMY_SP, Expr, ExprData, MemberExpression,
    NodeKindData, PropertyKey, SimpleAssignmentTarget, Stmt,
};
use swc_next_ecma_semantic::SymbolFlags;

use super::Wrapper;
use crate::context::{BoundIdentifier, HelperKind, TransformCtx};

#[derive(Default)]
pub(super) struct Captures(Vec<(Capture, BoundIdentifier, Stmt)>);

impl Captures {
    pub(super) fn is_empty(&self) -> bool {
        self.0.is_empty()
    }
    pub(super) fn into_statements(self) -> Vec<Stmt> {
        self.0
            .into_iter()
            .map(|(_, _, statement)| statement)
            .collect()
    }
}

#[derive(Clone, Copy, PartialEq)]
enum Capture {
    This,
    Arguments,
    NewTarget,
    SuperGet,
    SuperSet,
    SuperCall,
}

impl Capture {
    fn name(self) -> &'static str {
        match self {
            Self::This => "_this",
            Self::Arguments => "_arguments",
            Self::NewTarget => "_newTarget",
            Self::SuperGet => "_superGet",
            Self::SuperSet => "_superSet",
            Self::SuperCall => "_superCall",
        }
    }

    fn build(self, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        match self {
            Self::This => ctx.arrow([], |ctx, []| {
                ctx.add_node(|ast| ast.expr_this_expression(DUMMY_SP))
            }),
            Self::Arguments => ctx.arrow([], |ctx, []| {
                let name = ctx.ast.add_utf8("arguments");
                ctx.read_name(name, DUMMY_SP)
            }),
            Self::NewTarget => ctx.arrow([], |ctx, []| ctx.new_target()),
            Self::SuperGet => ctx.arrow(["_key"], |ctx, [key]| {
                Expr::MemberExpression(super_member(ctx, key))
            }),
            Self::SuperSet => ctx.arrow(["_key", "_value"], |ctx, [key, value]| {
                let member = super_member(ctx, key);
                let target = AssignmentTarget::SimpleAssignmentTarget(
                    SimpleAssignmentTarget::MemberExpression(member),
                );
                let right = value.read(ctx);
                ctx.add_node(|ast| {
                    ast.expr_assignment_expression(
                        DUMMY_SP,
                        target,
                        right,
                        AssignmentOperator::Assign,
                    )
                })
            }),
            Self::SuperCall => ctx.arrow(["_args"], |ctx, [args]| {
                let callee = ctx.add_node(|ast| ast.expr_super(DUMMY_SP));
                let args = args.read(ctx);
                let args = ctx.add_node(|ast| ast.argument_spread_element(DUMMY_SP, args));
                ctx.call(callee, [args])
            }),
        }
    }
}

fn super_member(ctx: &mut TransformCtx<'_, '_>, key: BoundIdentifier) -> MemberExpression {
    let key = key.read(ctx);
    ctx.add_node(|ast| {
        let object = ast.expr_super(DUMMY_SP);
        ast.member_expression(DUMMY_SP, object, PropertyKey::Expr(key), true, false)
    })
}

impl Wrapper {
    fn capture(&mut self, kind: Capture, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        if let Some((_, binding, _)) = self
            .captures
            .0
            .iter()
            .find(|(existing, _, _)| *existing == kind)
        {
            return binding.read(ctx);
        }
        let binding = BoundIdentifier::named(
            ctx,
            self.scope,
            kind.name(),
            SymbolFlags::FUNCTION_SCOPED_VAR,
        );
        let value = ctx.in_scope(self.scope, |ctx| kind.build(ctx));
        let declaration = ctx.var_statement(binding.identifier, value);
        self.captures.0.push((kind, binding, declaration));
        binding.read(ctx)
    }

    pub(super) fn lexical_expr(
        &mut self,
        expr: Expr,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<Expr> {
        let kind = match ctx.ast.expr_data(expr) {
            ExprData::ThisExpression(_) if self.arrow => Capture::This,
            ExprData::IdentifierReference(id)
                if self.arrow && ctx.ast.get_utf8(id.name(ctx.ast)) == "arguments" =>
            {
                if let Some(symbol) = ctx.reference_symbol(id.node_id()) {
                    let defining = ctx.semantic().scope_of_symbol(symbol);
                    let mut scope = ctx.current_scope();
                    while scope != self.scope {
                        if scope == defining {
                            return None;
                        }
                        scope = ctx.semantic().scope(scope).parent?;
                    }
                }
                Capture::Arguments
            }
            ExprData::MetaProperty(meta)
                if self.arrow && ctx.ast.get_utf8(meta.meta(ctx.ast).name(ctx.ast)) == "new" =>
            {
                Capture::NewTarget
            }
            ExprData::CallExpression(call) if call.callee(ctx.ast).is_super(ctx.ast) => {
                if !self.in_environment(ctx) {
                    return None;
                }
                let callee = self.capture(Capture::SuperCall, ctx);
                let args: Vec<_> = call
                    .arguments(ctx.ast)
                    .iter()
                    .map(|slot| Some(ctx.ast.get_node_in_sub_range(slot)))
                    .collect();
                let elems = ctx.ast.add_sub_range(args);
                let array = ctx.add_node(|ast| ast.expr_array_expression(DUMMY_SP, elems));
                return Some(ctx.call(callee, [Argument::Expr(array)]));
            }
            _ => return None,
        };
        if !self.in_environment(ctx) {
            return None;
        }
        if let Some(parent) = ctx.parent()
            && let NodeKindData::ObjectProperty(prop) = ctx.ast.kind_data(parent)
            && prop.value(ctx.ast) == expr
        {
            prop.set_shorthand(ctx.ast, false);
        }
        let callee = self.capture(kind, ctx);
        Some(ctx.call(callee, []))
    }

    /// Field initializers and static blocks establish their own receiver.
    /// Heritage and computed keys still evaluate in the enclosing environment.
    pub(super) fn in_environment(&self, ctx: &TransformCtx<'_, '_>) -> bool {
        let mut child = None;
        for id in ctx.ancestors() {
            if id == self.owner {
                return true;
            }
            match ctx.ast.kind_data(id) {
                NodeKindData::StaticBlock(_) => return false,
                NodeKindData::PropertyDefinition(field)
                    if field
                        .value(ctx.ast)
                        .is_some_and(|v| Some(v.node_id()) == child) =>
                {
                    return false;
                }
                _ => child = Some(id),
            }
        }
        false
    }

    pub(super) fn super_property(
        &mut self,
        member: MemberExpression,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        if !member.object(ctx.ast).is_super(ctx.ast) || !self.in_environment(ctx) {
            return;
        }
        let call = ctx
            .parent()
            .is_some_and(|parent| match ctx.ast.kind_data(parent) {
                NodeKindData::CallExpression(call) => {
                    call.callee(ctx.ast).node_id() == member.node_id()
                }
                NodeKindData::TaggedTemplateExpression(template) => {
                    template.tag(ctx.ast).node_id() == member.node_id()
                }
                _ => false,
            });
        let key = member.property(ctx.ast);
        let key = if let Some(id) = key.as_identifier_name(ctx.ast) {
            ctx.add_node(|ast| {
                ast.expr_string_literal(DUMMY_SP, id.name(ast).into(), ast.empty_utf8())
            })
        } else {
            key.as_expr(ctx.ast).expect("computed super property")
        };
        let get = self.capture(Capture::SuperGet, ctx);
        let set = self.capture(Capture::SuperSet, ctx);
        let receiver = self.capture(Capture::This, ctx);
        let helper = ctx.helper_callee(HelperKind::SuperReference, ctx.current_scope());
        let object = ctx.call(helper, [get, set, receiver, key].map(Argument::Expr));
        let name = ctx.ast.add_utf8(if call { "method" } else { "value" });
        let property = ctx.add_node(|ast| ast.identifier_name(DUMMY_SP, name));
        member.set_property(ctx.ast, PropertyKey::IdentifierName(property));
        member.set_object(ctx.ast, object);
        member.set_computed(ctx.ast, false);
    }
}
