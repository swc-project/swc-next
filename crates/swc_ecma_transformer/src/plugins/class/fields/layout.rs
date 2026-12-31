use super::private_name;
use crate::{Feature, TransformerOptions, context::TransformCtx};
use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{ClassBody, ClassElementData, Function, MethodDefinitionKind, PropertyKey};

#[derive(Default)]
pub(super) struct Layout<'a> {
    pub constructor: Option<Function>,
    pub private: FxHashMap<&'a str, usize>,
    pub instance: bool,
    pub statics: bool,
    pub computed: bool,
    fields: bool,
    blocks: bool,
    private_methods: bool,
}

impl<'a> Layout<'a> {
    pub fn read(
        body: ClassBody,
        options: &TransformerOptions,
        ctx: &mut TransformCtx<'_, 'a>,
    ) -> Option<Self> {
        let fields = options.lower_class_fields();
        let methods = options.should_lower(Feature::PrivateMethods);
        if !fields && !methods {
            return None;
        }
        let mut layout = Self::default();
        for slot in body.body(ctx.ast).iter() {
            let elem = ctx.ast.get_node_in_sub_range(slot);
            match ctx.ast.class_element_data(elem) {
                ClassElementData::PropertyDefinition(field) => {
                    if !field.decorators(ctx.ast).is_empty()
                        || field.accessor(ctx.ast)
                        || field.declare(ctx.ast)
                        || field.r#abstract(ctx.ast)
                    {
                        return None;
                    }
                    layout.fields = true;
                    layout.record(field.key(ctx.ast), field.r#static(ctx.ast), ctx);
                    layout.computed |=
                        field.computed(ctx.ast) && ctx.static_key(field.key(ctx.ast)).is_none();
                }
                ClassElementData::MethodDefinition(method) => {
                    if method.kind(ctx.ast) == MethodDefinitionKind::Constructor {
                        layout.constructor = Some(method.value(ctx.ast));
                    } else if private_name(method.key(ctx.ast), ctx).is_some() {
                        layout.private_methods = true;
                        layout.record(method.key(ctx.ast), method.r#static(ctx.ast), ctx);
                    }
                }
                ClassElementData::StaticBlock(_) => {
                    layout.statics = true;
                    layout.blocks = true;
                }
                _ => {}
            }
        }
        // A lowered private method must be branded before every field.
        // A static block on a platform without fields cannot use a
        // synthetic private field as its fallback.
        let lower = fields
            && (layout.fields || layout.blocks && options.should_lower(Feature::StaticBlocks))
            || methods && layout.private_methods;
        lower.then_some(layout)
    }

    fn record(&mut self, key: PropertyKey, is_static: bool, ctx: &TransformCtx<'_, 'a>) {
        self.instance |= !is_static;
        self.statics |= is_static;
        if let Some(name) = private_name(key, ctx) {
            let slot = self.private.len();
            self.private.entry(name).or_insert(slot);
        }
    }

    pub fn direct(&self) -> bool {
        self.constructor.is_none() && !self.statics && self.private.is_empty() && !self.computed
    }
}
