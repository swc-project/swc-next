//! `cargo run --example private_property_in_object`
//!
//! ```js
#![doc = include_str!("../../../examples/private_property_in_object/input.js")]
//! ```

use super::{
    binding::{ClassBinding, index},
    static_block,
};
use crate::context::{HelperKind, TransformCtx};
use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    BinaryOperator, Class, ClassElementData, ClassType, DUMMY_SP, Expr, PropertyDefinition,
    PropertyKey,
};

#[cfg(feature = "checks")]
crate::checks::feature_checks! {
    PrivateInObject => BinaryExpression(ast, expr) {
        expr.operator(ast) == BinaryOperator::In && expr.left(ast).is_private_identifier(ast)
    }
}

struct Brand {
    slot: usize,
    field: Option<PropertyDefinition>,
    used: bool,
}

#[derive(Default)]
pub(super) struct NativeBrands<'a> {
    names: FxHashMap<&'a str, Brand>,
    binding: Option<ClassBinding>,
    methods: [bool; 2],
}

pub(super) fn private_name<'a>(key: PropertyKey, ctx: &TransformCtx<'_, 'a>) -> Option<&'a str> {
    let id = key.as_expr(ctx.ast)?.as_private_identifier(ctx.ast)?;
    Some(ctx.ast.get_utf8(id.name(ctx.ast)))
}

impl<'a> NativeBrands<'a> {
    pub fn read(class: Class, ctx: &TransformCtx<'_, 'a>) -> Self {
        let mut brands = Self::default();
        for element in ctx.container_class_body(class.body(ctx.ast)) {
            let (key, is_static, field) = match ctx.ast.class_element_data(element) {
                ClassElementData::PropertyDefinition(field) => (
                    field.key(ctx.ast),
                    field.r#static(ctx.ast),
                    (!field.accessor(ctx.ast)).then_some(field),
                ),
                ClassElementData::MethodDefinition(method) => {
                    (method.key(ctx.ast), method.r#static(ctx.ast), None)
                }
                _ => continue,
            };
            let Some(name) = private_name(key, ctx) else {
                continue;
            };
            // Private methods and accessors share one brand on each side.
            let slot = if field.is_some() {
                brands.names.len() + 2
            } else {
                usize::from(is_static)
            };
            brands.names.insert(
                name,
                Brand {
                    slot,
                    field,
                    used: false,
                },
            );
        }
        brands
    }

    pub fn has_names(&self) -> bool {
        !self.names.is_empty()
    }

    pub fn contains(&self, name: &str) -> bool {
        self.names.contains_key(name)
    }

    pub fn check(
        &mut self,
        class: Class,
        name: &str,
        receiver: Expr,
        ctx: &mut TransformCtx<'_, 'a>,
    ) -> Expr {
        let brand = self.names.get_mut(name).expect("resolved private name");
        brand.used = true;
        if brand.field.is_none() {
            self.methods[brand.slot] = true;
        }
        let binding = self
            .binding
            .get_or_insert_with(|| ClassBinding::new(class, "_brands", ctx));
        let slot = index(brand.slot, ctx);
        binding.call("has", [slot, receiver], ctx)
    }

    pub fn finish(self, class: Class, value: Expr, ctx: &mut TransformCtx<'_, 'a>) -> Expr {
        let Some(binding) = self.binding else {
            return value;
        };
        let body = class.body(ctx.ast);
        for (name, brand) in self.names {
            if !brand.used {
                continue;
            }
            let Some(field) = brand.field else { continue };
            let slot = index(brand.slot, ctx);
            let this = ctx.add_node(|ast| ast.expr_this_expression(DUMMY_SP));
            let init = if let Some(mut init) = field.value(ctx.ast) {
                if static_block::anonymous_function_or_class(init, ctx.ast) {
                    let name = ctx.ast.add_utf8(&format!("#{name}"));
                    init = static_block::set_function_name(
                        init,
                        static_block::InferredName::String(name.into()),
                        ctx.current_scope(),
                        ctx,
                    );
                }
                binding.call("add", [slot, this, init], ctx)
            } else {
                binding.call("add", [slot, this], ctx)
            };
            field.set_value(ctx.ast, Some(init));
        }
        let mut names = static_block::private_names(body, ctx);
        for (slot, used) in self.methods.into_iter().enumerate() {
            if !used {
                continue;
            }
            let is_static = slot == 1;
            let key = static_block::private_name(&mut names, ctx);
            let slot = index(slot, ctx);
            let this = ctx.add_node(|ast| ast.expr_this_expression(DUMMY_SP));
            let init = binding.call("add", [slot, this], ctx);
            let field = static_block::private_field(key, init, DUMMY_SP, ctx);
            field
                .as_property_definition(ctx.ast)
                .unwrap()
                .set_static(ctx.ast, is_static);
            ctx.container_class_body_mut(body).insert(0, field);
        }
        // A class expression wrapped in a call no longer has a syntactic
        // name. Restore it before the user's first static initializer.
        if class.class_type(ctx.ast) == ClassType::ClassExpression && value == Expr::Class(class) {
            let ancestors = ctx.ancestors().skip(1).collect::<Vec<_>>();
            if let Some(name) = static_block::inferred_name(class, ancestors, binding.parent, ctx) {
                let name = static_block::prepare_inferred_name(name, ctx.current_scope(), ctx);
                let this = ctx.add_node(|ast| ast.expr_this_expression(DUMMY_SP));
                let set = static_block::set_function_name(this, name, ctx.current_scope(), ctx);
                let key = static_block::private_name(&mut names, ctx);
                let field = static_block::private_field(key, set, DUMMY_SP, ctx);
                ctx.container_class_body_mut(body).insert(0, field);
            }
        }
        ctx.container_flush(crate::context::ContainerOwner::ClassBody(body));
        let factory = ctx.helper_reference(HelperKind::PrivateBrand, binding.parent);
        let init = ctx.call(factory, []);
        binding.finish(class, value, init, ctx)
    }
}

pub(super) fn operands<'a>(expr: Expr, ctx: &TransformCtx<'_, 'a>) -> Option<(&'a str, Expr)> {
    let binary = expr.as_binary_expression(ctx.ast)?;
    if binary.operator(ctx.ast) != BinaryOperator::In {
        return None;
    }
    let id = binary.left(ctx.ast).as_private_identifier(ctx.ast)?;
    Some((ctx.ast.get_utf8(id.name(ctx.ast)), binary.right(ctx.ast)))
}
