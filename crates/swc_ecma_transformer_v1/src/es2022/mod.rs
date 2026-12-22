//! ES2022 transform options. RegExp features are configured separately.

use swc_next_ecma_ast::{Ast, Diagnostic};

use crate::common::TraverseCtx;

pub(crate) use self::private_property_in_object::PrivatePropertyInObjectPass;
pub use self::{
    class_fields_use_set::ClassFieldsUseSetOptions,
    class_properties::Config as ClassPropertiesOptions,
};

mod class_fields_use_set;
mod class_properties;
mod class_static_block;
pub(crate) mod optional_chaining_impl;
mod private_property_in_object;
mod temporary_vars;

/// Selects ES2022 transforms. All transforms are disabled by default.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ES2022Options {
    /// Convert class-field initialization from define to assignment semantics.
    pub class_fields_use_set: Option<ClassFieldsUseSetOptions>,
    /// Lower class static blocks before class-property lowering.
    pub static_blocks: bool,
    /// Lower public/private class fields and private methods/accessors.
    /// `None` disables the pass.
    pub class_properties: Option<ClassPropertiesOptions>,
    /// Lower private-brand checks (`#field in object`).
    pub private_in_object: bool,
}

pub(crate) fn transform_classes(
    ast: &mut Ast<'_>,
    ctx: &mut TraverseCtx<'_>,
    options: ES2022Options,
) -> Vec<Diagnostic> {
    if let Some(config) = options.class_fields_use_set {
        class_fields_use_set::class_fields_use_set(ast, ctx.resolver, config);
    }
    if options.static_blocks && ctx.resolver.features().static_block() {
        class_static_block::pass(ast, &mut ctx.static_blocks);
    }
    options
        .class_properties
        .map(|config| class_properties::class_properties(ast, ctx, config))
        .unwrap_or_default()
}
