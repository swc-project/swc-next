//! Class elements share private-name resolution and initialization order.
//! Only the body introduces private names. A nested class's heritage
//! expression still resolves names in the outer environment.
mod access;
mod binding;
mod fields;
mod output;
mod private_in;
mod static_block;

use swc_next_ecma_ast::{BindingIdentifier, Class, Expr, MemberExpression, TraverseAction};

use crate::{Feature, TransformerOptions, context::TransformCtx};
pub(crate) use access::PrivateAccess;
use fields::Fields;
pub(crate) use output::Output;
use private_in::NativeBrands;
use static_block::StaticBlocks;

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
}

impl<'a> Classes<'a> {
    pub fn enter_class_body(
        &mut self,
        class: Class,
        parameters: &[BindingIdentifier],
        options: &TransformerOptions,
        ctx: &mut TransformCtx<'_, 'a>,
    ) -> bool {
        let body = class.body(ctx.ast);
        if let Some(fields) = Fields::enter(class, parameters, options, ctx) {
            self.stack.push((class, Members::Lowered(fields)));
            return true;
        }
        if options.should_lower(Feature::PrivateInObject) || !self.stack.is_empty() {
            let brands = NativeBrands::read(class, ctx);
            if brands.has_names() {
                self.stack.push((class, Members::Native(brands)));
            }
        }
        if options.should_lower(Feature::StaticBlocks) {
            self.static_blocks.enter_class_body(body, ctx);
        }
        false
    }

    pub fn member(&mut self, node: MemberExpression, ctx: &mut TransformCtx<'_, 'a>) {
        if self.stack.is_empty() {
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
        let (_, current) = self.stack.last()?;
        if let Members::Lowered(fields) = current
            && let Some(expr) = fields.constructor_expr(node, ctx)
        {
            return Some(expr);
        }
        let (name, receiver) = private_in::operands(node, ctx)?;
        let (class, members) = self
            .stack
            .iter_mut()
            .rev()
            .find(|(_, members)| members.contains(name))?;
        match members {
            Members::Native(brands) if options.should_lower(Feature::PrivateInObject) => {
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
                Members::Lowered(fields) => return fields.finish(class, ctx),
            }
        } else {
            value
        };
        if result == Expr::Class(class) {
            Output::Keep
        } else {
            Output::Expression(result)
        }
    }
}
