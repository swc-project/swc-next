//! Class elements share private-name resolution and initialization order.
//! Only the body introduces private names. A nested class's heritage
//! expression still resolves names in the outer environment.
mod access;
mod binding;
mod decorators;
pub use decorators::{DecoratorOptions, DecoratorVersion};
mod fields;
mod output;
mod private_in;
mod static_block;

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    BindingIdentifier, Class, Expr, MemberExpression, NodeId, NodeKindData, TraverseAction,
};

use crate::{Feature, FeatureSet, TransformerOptions, context::TransformCtx};
pub(crate) use access::PrivateAccess;
use fields::Fields;
pub(crate) use output::{Output, inner_name};
use private_in::NativeBrands;
use static_block::StaticBlocks;
pub(crate) use static_block::anonymous_function_or_class;

pub(crate) const FEATURES: FeatureSet = FeatureSet::of(&[
    Feature::ClassFields,
    Feature::PrivateMethods,
    Feature::PrivateInObject,
    Feature::StaticBlocks,
]);

#[cfg(feature = "checks")]
pub(crate) fn checks(checks: &mut crate::checks::Checks<'_>) {
    fields::checks(checks);
    private_in::checks(checks);
    static_block::checks(checks);
    decorators::checks(checks);
}

enum Members<'a> {
    Native(NativeBrands<'a>),
    Lowered(Fields<'a>),
}

impl Members<'_> {
    fn contains(&self, name: &str) -> bool {
        match self {
            Self::Native(brands) => brands.contains(name),
            Self::Lowered(fields) => fields.private.contains_key(name),
        }
    }
}

#[derive(Default)]
pub(crate) struct Classes<'a> {
    stack: Vec<(Class, Members<'a>)>,
    pub access: PrivateAccess,
    static_blocks: StaticBlocks,
    field_names: FxHashMap<NodeId, Expr>,
}

impl<'a> Classes<'a> {
    pub fn enter_class(
        &mut self,
        class: Class,
        options: DecoratorOptions,
        enum_types: Option<&FxHashMap<swc_next_ecma_ast::SymbolId, &'static str>>,
        ctx: &mut TransformCtx<'_, 'a>,
    ) {
        if options.version == DecoratorVersion::Legacy {
            decorators::prepare_legacy(class, options.metadata, enum_types, ctx);
        }
    }

    pub fn enter_class_body(
        &mut self,
        class: Class,
        parameters: &[BindingIdentifier],
        options: &TransformerOptions,
        ctx: &mut TransformCtx<'_, 'a>,
    ) -> bool {
        let body = class.body(ctx.ast);
        if let Some(fields) = Fields::enter(class, parameters, options, &mut self.field_names, ctx)
        {
            self.stack.push((class, Members::Lowered(fields)));
            return true;
        }
        if ctx.active(Feature::PrivateInObject) || !self.stack.is_empty() {
            let brands = NativeBrands::read(class, ctx);
            if brands.has_names() {
                self.stack.push((class, Members::Native(brands)));
            }
        }
        if ctx.active(Feature::StaticBlocks) {
            self.static_blocks.enter_class_body(body, ctx);
        }
        false
    }

    pub fn has_active_members(&self) -> bool {
        !self.stack.is_empty()
    }

    /// Only decorated classes redirect reads of their binding to a replacement.
    #[inline]
    pub fn needs_reference(&self, options: &TransformerOptions) -> bool {
        options.decorators.is_some() && self.has_active_members()
    }

    pub fn member(&mut self, node: MemberExpression, ctx: &mut TransformCtx<'_, 'a>) {
        if node.object(ctx.ast).is_super(ctx.ast) {
            if let Some(home) = fields::enclosing_method(ctx) {
                for (_, members) in self.stack.iter().rev() {
                    if let Members::Lowered(fields) = members
                        && fields.static_methods.contains(&home)
                    {
                        fields.state().static_super(node, ctx);
                        break;
                    }
                }
            }
            return;
        }
        let Some(name) = private_in::private_name(node.property(ctx.ast), ctx) else {
            return;
        };
        if let Some((_, Members::Lowered(fields))) = self
            .stack
            .iter()
            .rev()
            .find(|(_, members)| members.contains(name))
        {
            self.access
                .member(node, fields.state().id, fields.private[name], ctx);
        }
    }

    pub fn exit_expr(
        &mut self,
        node: Expr,
        options: &TransformerOptions,
        ctx: &mut TransformCtx<'_, 'a>,
    ) -> Option<Expr> {
        if self.needs_reference(options) && node.is_identifier_reference(ctx.ast) {
            let symbol = ctx.reference_symbol(node.node_id())?;
            for (_, members) in self.stack.iter().rev() {
                if let Members::Lowered(fields) = members
                    && fields.class_symbol == Some(symbol)
                {
                    if let Some(parent) = ctx.parent()
                        && let NodeKindData::ObjectProperty(property) = ctx.ast.kind_data(parent)
                        && property.shorthand(ctx.ast)
                    {
                        property.set_shorthand(ctx.ast, false);
                    }
                    let state = fields.state().id.read(ctx);
                    let decorators = ctx.member(state, "decorators");
                    return Some(ctx.member(decorators, "value"));
                }
            }
            return None;
        }
        // A nested class's computed keys and decorators still execute
        // inside the surrounding derived constructor.
        if node.is_meta_property(ctx.ast)
            || node
                .as_call_expression(ctx.ast)
                .is_some_and(|call| call.callee(ctx.ast).is_super(ctx.ast))
        {
            for (_, members) in self.stack.iter().rev() {
                if let Members::Lowered(fields) = members
                    && let Some(expr) = fields.constructor_expr(node, ctx)
                {
                    return Some(expr);
                }
            }
        }
        let (name, receiver) = private_in::operands(node, ctx)?;
        let (class, members) = self
            .stack
            .iter_mut()
            .rev()
            .find(|(_, members)| members.contains(name))?;
        match members {
            Members::Native(brands) if ctx.active(Feature::PrivateInObject) => {
                Some(brands.check(*class, name, receiver, ctx))
            }
            Members::Native(_) => None,
            Members::Lowered(fields) => {
                let slot = binding::index(fields.private[name], ctx);
                Some(fields.state().call("has", [slot, receiver], ctx))
            }
        }
    }

    pub fn exit_class(&mut self, class: Class, ctx: &mut TransformCtx<'_, 'a>) -> Output {
        let name = self.field_names.remove(&class.node_id());
        let value = match self.static_blocks.exit_class(class, ctx) {
            TraverseAction::ReplaceSkip(value) => value,
            _ => Expr::Class(class),
        };
        let result = if self
            .stack
            .last()
            .is_some_and(|(current, _)| *current == class)
        {
            let (_, members) = self.stack.pop().expect("current class");
            match members {
                Members::Native(brands) => brands.finish(class, value, ctx),
                Members::Lowered(fields) => match fields.finish(class, name, ctx) {
                    Output::Keep => value,
                    output => return output,
                },
            }
        } else {
            value
        };
        if let Some(name) = name {
            return Output::Expression(ctx.call_set_function_name(
                result,
                name,
                ctx.current_scope(),
            ));
        }
        if result == Expr::Class(class) {
            Output::Keep
        } else {
            Output::Expression(result)
        }
    }
}
