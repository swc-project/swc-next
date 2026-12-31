//! `cargo run --example legacy_decorators`
//!
//! ```js
#![doc = include_str!("../../../../examples/legacy_decorators/input.js")]
//! ```

use swc_next_ecma_ast::{
    Argument, CallExpression, Class, ClassElementData, DUMMY_SP, Decorator, Diagnostic, Expr,
    FormalParameterItemData, FormalParameters, GetSpan, MethodDefinitionKind, ScopeId, SetSpan,
    SubRange,
};

use super::{ClassBinding, array, index, metadata::Metadata};
use crate::context::{HelperKind, TransformCtx};

/// Capture types before erasure. Keep each list in the input traversal so
/// expressions inside it retain their surrounding function environment.
pub(crate) fn prepare(
    class: Class,
    emit_metadata: bool,
    enum_types: Option<&rustc_hash::FxHashMap<swc_next_ecma_ast::SymbolId, &'static str>>,
    ctx: &mut TransformCtx<'_, '_>,
) {
    let metadata = emit_metadata.then(|| Metadata::new(class, enum_types, ctx));
    let mut class_list = expressions(class.decorators(ctx.ast), ctx);
    for slot in class.body(ctx.ast).body(ctx.ast).iter() {
        let element = ctx.ast.get_node_in_sub_range(slot);
        match ctx.ast.class_element_data(element) {
            ClassElementData::MethodDefinition(method) => {
                let mut list = expressions(method.decorators(ctx.ast), ctx);
                let function = method.value(ctx.ast);
                parameters(function.params(ctx.ast), &mut list, ctx);
                if method.kind(ctx.ast) == MethodDefinitionKind::Constructor {
                    class_list.extend(list);
                    if !class_list.is_empty()
                        && let Some(metadata) = &metadata
                    {
                        metadata.method(method, &mut class_list, ctx);
                    }
                    method.set_decorators(ctx.ast, SubRange::empty());
                    continue;
                }
                if list.is_empty() {
                    continue;
                }
                if super::super::private_in::private_name(method.key(ctx.ast), ctx).is_some() {
                    ctx.report(Diagnostic::error(
                        "Legacy decorators require public members",
                        method.span(ctx.ast),
                    ));
                }
                if let Some(metadata) = &metadata {
                    metadata.method(method, &mut list, ctx);
                }
                let list = group(list, ctx);
                method.set_decorators(ctx.ast, list);
            }
            ClassElementData::PropertyDefinition(field)
                if !field.decorators(ctx.ast).is_empty() =>
            {
                if super::super::private_in::private_name(field.key(ctx.ast), ctx).is_some() {
                    ctx.report(Diagnostic::error(
                        "Legacy decorators require public members",
                        field.span(ctx.ast),
                    ));
                }
                let mut list = expressions(field.decorators(ctx.ast), ctx);
                if let Some(metadata) = &metadata
                    && let Some(ann) = field.type_annotation(ctx.ast)
                {
                    metadata.property(ann, &mut list, ctx);
                }
                let list = group(list, ctx);
                field.set_decorators(ctx.ast, list);
            }
            _ => {}
        }
    }
    if !class_list.is_empty() {
        let list = group(class_list, ctx);
        class.set_decorators(ctx.ast, list);
    }
}

fn expressions(decorators: SubRange<Decorator>, ctx: &TransformCtx<'_, '_>) -> Vec<Expr> {
    decorators
        .iter()
        .map(|slot| ctx.ast.get_node_in_sub_range(slot).expression(ctx.ast))
        .collect()
}

fn group(values: Vec<Expr>, ctx: &mut TransformCtx<'_, '_>) -> SubRange<Decorator> {
    let list = array(values, ctx);
    let decorator = ctx.add_node(|ast| ast.decorator(DUMMY_SP, list));
    ctx.ast.add_sub_range([decorator])
}

fn parameters(params: FormalParameters, list: &mut Vec<Expr>, ctx: &mut TransformCtx<'_, '_>) {
    let items = params.items(ctx.ast);
    for (i, slot) in items.iter().enumerate() {
        let item = ctx.ast.get_node_in_sub_range(slot);
        let param = match ctx.ast.formal_parameter_item_data(item) {
            FormalParameterItemData::FormalParameter(p) => p,
            FormalParameterItemData::TsParameterProperty(prop) => {
                append_params(i, prop.decorators(ctx.ast), list, ctx);
                prop.set_decorators(ctx.ast, SubRange::empty());
                prop.parameter(ctx.ast)
            }
        };
        append_params(i, param.decorators(ctx.ast), list, ctx);
        param.set_decorators(ctx.ast, SubRange::empty());
    }
    if let Some(rest) = params.rest(ctx.ast) {
        append_params(items.len(), rest.decorators(ctx.ast), list, ctx);
        rest.set_decorators(ctx.ast, SubRange::empty());
    }
}

fn append_params(
    position: usize,
    decorators: SubRange<Decorator>,
    list: &mut Vec<Expr>,
    ctx: &mut TransformCtx<'_, '_>,
) {
    for slot in decorators.iter() {
        let decorator = ctx.ast.get_node_in_sub_range(slot);
        let expr = decorator.expression(ctx.ast);
        let helper = ctx.helper_reference(HelperKind::DecorateParam, ctx.current_scope());
        let i = index(position, ctx);
        let application = ctx.call(helper, [i, expr].map(Argument::Expr));
        application.set_span(ctx.ast, decorator.span(ctx.ast));
        list.push(application);
    }
}

/// A computed name is evaluated as the class is defined. The decorator
/// expressions are evaluated and applied afterwards, in instance, static,
/// class order. Keeping the list as the last operand until class exit lets
/// the shared visitor lower await, yield and all other children exactly once.
#[derive(Default)]
pub(super) struct Members {
    groups: [Vec<(usize, CallExpression)>; 2],
}

impl Members {
    pub(super) fn push(&mut self, position: usize, is_static: bool, call: CallExpression) {
        self.groups[usize::from(is_static)].push((position, call));
    }

    pub(super) fn finish(
        self,
        class: Option<Expr>,
        state: &ClassBinding,
        source: ScopeId,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Applications {
        let mut members = Vec::new();
        let target = ctx.current_scope();
        for (position, call) in self.groups.into_iter().flatten() {
            let mut args = call.arguments(ctx.ast);
            let last = args.split_off(args.len() - 1);
            let list = last
                .get_node(ctx.ast, 0)
                .and_then(|arg| arg.as_expr(ctx.ast))
                .expect("decorator list");
            call.set_arguments(ctx.ast, args);
            ctx.move_subtree_to_scope(list, source, target);
            let slot = index(position, ctx);
            members.push(state.decorator_call("apply", [slot, list], ctx));
        }
        let replace = class.map(|list| {
            ctx.move_subtree_to_scope(list, source, target);
            state.decorator_call("replace", [list], ctx)
        });
        Applications { members, replace }
    }
}

#[derive(Default)]
pub struct Applications {
    pub members: Vec<Expr>,
    pub replace: Option<Expr>,
}

impl Applications {
    /// Anonymous exports and expressions have no outer binding to assign.
    pub fn expression(
        self,
        value: Expr,
        state: &ClassBinding,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Expr {
        if self.members.is_empty() && self.replace.is_none() {
            return value;
        }
        let result = self.replace.unwrap_or_else(|| {
            let id = state.id.read(ctx);
            let decorators = ctx.member(id, "decorators");
            ctx.member(decorators, "value")
        });
        let expressions = ctx
            .ast
            .add_sub_range(std::iter::once(value).chain(self.members).chain([result]));
        ctx.add_node(|ast| ast.expr_sequence_expression(DUMMY_SP, expressions))
    }
}
