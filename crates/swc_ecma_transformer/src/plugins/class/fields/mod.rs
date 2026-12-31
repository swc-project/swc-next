//! `cargo run --example class_properties`
//!
//! ```js
#![doc = include_str!("../../../../examples/class_properties/input.js")]
//! ```

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    BindingIdentifier, Class, ClassElementData, ClassType, DUMMY_SP, Diagnostic, Expr, Function,
    GetSpan, MethodDefinition, NodeId, NodeKindData, PropertyKey, SymbolId,
};

use super::{
    Output,
    binding::{ClassBinding, index},
    decorators::Decorators,
    private_in::private_name,
    static_block::{self, InferredName},
};
use crate::{
    Assumptions, TransformerOptions,
    context::{BoundIdentifier, HelperKind, TransformCtx},
};
use layout::Layout;
use method::Method;

mod layout;
mod method;
mod property;

#[cfg(feature = "checks")]
pub(super) fn checks(checks: &mut crate::checks::Checks<'_>) {
    use swc_next_ecma_ast::NodeKind;

    if checks.options.lower_class_fields() {
        checks.reject("ClassFields", &[NodeKind::Class], |ast, node, _| {
            let NodeKindData::Class(class) = node else {
                return false;
            };
            !class.declare(ast)
                && class.body(ast).body(ast).iter().any(|slot| {
                    ast.get_node_in_sub_range(slot)
                        .as_property_definition(ast)
                        // Auto-accessors belong to the decorators plug-in.
                        .is_some_and(|field| {
                            !field.accessor(ast) && !field.declare(ast) && !field.r#abstract(ast)
                        })
                })
        });
    }
    if checks.options.should_lower(crate::Feature::PrivateMethods) {
        checks.reject("PrivateMethods", &[NodeKind::MethodDefinition], |ast, node, _| {
            matches!(node, NodeKindData::MethodDefinition(method) if method.key(ast).as_expr(ast)
                .is_some_and(|key| key.is_private_identifier(ast)))
        });
    }
}

pub(super) struct Fields<'a> {
    pub private: FxHashMap<&'a str, usize>,
    binding: Option<ClassBinding>,
    mode: usize,
    decorators: Option<Decorators>,
    pub class_symbol: Option<SymbolId>,
    pub static_methods: Vec<Function>,
    use_set: bool,
    derived: Option<Function>,
    init_params: Option<BoundIdentifier>,
    direct: Option<Function>,
}

impl<'a> Fields<'a> {
    pub fn enter(
        class: Class,
        parameters: &[BindingIdentifier],
        options: &TransformerOptions,
        names: &mut FxHashMap<NodeId, Expr>,
        ctx: &mut TransformCtx<'_, 'a>,
    ) -> Option<Self> {
        let body = class.body(ctx.ast);
        let layout = Layout::read(class, options, ctx)?;
        let flags = options.assumptions;
        let direct = layout.direct();
        let mode = if layout.private.is_empty() {
            0
        } else {
            let props = flags.contains(Assumptions::PRIVATE_FIELDS_AS_PROPERTIES);
            let symbols = flags.contains(Assumptions::PRIVATE_FIELDS_AS_SYMBOLS);
            if props && symbols {
                ctx.report(Diagnostic::error(
                    "privateFieldsAsProperties and privateFieldsAsSymbols are mutually exclusive",
                    class.span(ctx.ast),
                ));
            }
            if symbols { 2 } else { usize::from(props) }
        };
        let mut fields = Self {
            private: layout.private,
            binding: (!direct).then(|| ClassBinding::new(class, "_class", ctx)),
            mode,
            class_symbol: class
                .id(ctx.ast)
                .filter(|_| layout.decorated && !class.decorators(ctx.ast).is_empty())
                .and_then(|id| ctx.semantic().symbol_of(id.node_id())),
            static_methods: Vec::new(),
            decorators: layout.decorated.then(|| {
                Decorators::take(
                    class,
                    options.decorators.expect("decorators enabled").version,
                    ctx,
                )
            }),
            use_set: flags.contains(Assumptions::SET_PUBLIC_CLASS_FIELDS),
            derived: None,
            init_params: None,
            direct: None,
        };
        let derived = class.super_class(ctx.ast).is_some();
        let mut instance = layout.instance.then(|| Method::new(ctx));
        let mut statics = layout.statics.then(|| Method::new(ctx));
        if let Some(statics) = &statics
            && fields.may_replace()
        {
            fields.static_methods.push(statics.function);
        }
        if let Some(method) = &mut instance
            && direct
            && derived
        {
            method.super_call(ctx);
        }
        if !parameters.is_empty() {
            instance
                .as_ref()
                .expect("parameter initializer")
                .parameter_fields(body, parameters.len(), ctx);
        }
        let elements = body.body(ctx.ast);
        let mut members = Vec::with_capacity(elements.len() + 2);
        let mut pending = Vec::new();
        for (position, slot) in elements.iter().enumerate() {
            let member = ctx.ast.get_node_in_sub_range(slot);
            match ctx.ast.class_element_data(member) {
                ClassElementData::PropertyDefinition(field) => {
                    if Layout::type_only(field, ctx) {
                        members.push(member);
                        continue;
                    }
                    let method = if field.r#static(ctx.ast) {
                        &mut statics
                    } else {
                        &mut instance
                    };
                    fields.property(
                        field,
                        position,
                        &mut pending,
                        method.as_mut().expect("field initializer"),
                        names,
                        ctx,
                    );
                }
                ClassElementData::StaticBlock(block) => {
                    let method = statics.as_mut().expect("static initializer");
                    let arrow = static_block::block_to_arrow(block, false, method.scope, ctx);
                    let call = ctx.call(arrow, []);
                    method.push(call, ctx);
                }
                ClassElementData::MethodDefinition(method) => {
                    if fields.may_replace()
                        && method.r#static(ctx.ast)
                        && private_name(method.key(ctx.ast), ctx).is_some()
                    {
                        fields.static_methods.push(method.value(ctx.ast));
                    }
                    fields.method_key(method, position, &mut pending, ctx);
                    members.push(member);
                }
                _ => members.push(member),
            }
        }

        if let Some(method) = instance {
            if direct {
                fields.direct = Some(method.function);
                members.insert(0, method.constructor(ctx));
            } else {
                let binding = fields.state();
                members.push(method.initializer(binding, false, &mut pending, ctx));
                let constructor = if let Some(function) = layout.constructor {
                    function
                } else {
                    let mut method = Method::new(ctx);
                    if derived {
                        method.super_call(ctx);
                    }
                    let function = method.function;
                    members.insert(0, method.constructor(ctx));
                    function
                };
                if !derived || !parameters.is_empty() {
                    fields.init_params =
                        method::prepend_init(constructor, binding, parameters, derived, ctx);
                }
                fields.derived = derived.then_some(constructor);
            }
        }
        if let Some(method) = statics {
            members.push(method.initializer(fields.state(), true, &mut pending, ctx));
        }
        debug_assert!(pending.is_empty());
        let elements = ctx.ast.add_sub_range(members);
        body.set_body(ctx.ast, elements);
        Some(fields)
    }

    fn may_replace(&self) -> bool {
        self.decorators
            .as_ref()
            .is_some_and(Decorators::may_replace)
    }

    pub fn state(&self) -> &ClassBinding {
        self.binding.as_ref().expect("class has runtime state")
    }

    // A computed field key stays in the class until evaluation. Attach its
    // conversion to the next computed method, or to the initializer method,
    // to preserve its position relative to extends and other computed keys.
    fn method_key(
        &mut self,
        method: MethodDefinition,
        position: usize,
        pending: &mut Vec<Expr>,
        ctx: &mut TransformCtx<'_, 'a>,
    ) {
        let key = method.key(ctx.ast);
        let private = private_name(key, ctx);
        let decoration = self.decorators.as_mut().and_then(|d| {
            d.method(
                method,
                position,
                private.map(|name| self.private[name]),
                self.binding.as_ref().expect("decorator state"),
                ctx,
            )
        });
        let value = if let Some(name) = private {
            pending.extend(decoration);
            let slot = index(self.private[name], ctx);
            let label = ctx.ast.add_utf8(&format!("#{name}"));
            let name = ctx
                .add_node(|ast| ast.expr_string_literal(DUMMY_SP, label.into(), ast.empty_utf8()));
            let is_static =
                ctx.add_node(|ast| ast.expr_boolean_literal(DUMMY_SP, method.r#static(ast)));
            self.state().call("method", [slot, name, is_static], ctx)
        } else if let Some(key) = decoration {
            key
        } else if method.computed(ctx.ast) && !pending.is_empty() {
            key.as_expr(ctx.ast).expect("computed method name")
        } else {
            return;
        };
        let key = prepend_keys(pending, value, ctx);
        method.set_key(ctx.ast, PropertyKey::Expr(key));
        method.set_computed(ctx.ast, true);
    }

    pub fn constructor_expr(&self, node: Expr, ctx: &mut TransformCtx<'_, '_>) -> Option<Expr> {
        if let Some(function) = self.derived
            && node
                .as_call_expression(ctx.ast)
                .is_some_and(|call| call.callee(ctx.ast).is_super(ctx.ast))
            && enclosing_method(ctx) == Some(function)
        {
            if let Some(init) = self.init_params {
                let callee = init.read(ctx);
                let call = ctx.call(callee, []);
                let items = ctx.ast.add_sub_range([node, call]);
                return Some(ctx.add_node(|ast| ast.expr_sequence_expression(DUMMY_SP, items)));
            }
            return Some(self.state().call("init", [node], ctx));
        }
        if let Some(function) = self.direct
            && node
                .as_meta_property(ctx.ast)
                .is_some_and(|meta| ctx.ast.get_utf8(meta.meta(ctx.ast).name(ctx.ast)) == "new")
            && enclosing_method(ctx) == Some(function)
        {
            return Some(ctx.undefined());
        }
        None
    }

    pub fn finish(
        self,
        class: Class,
        field_name: Option<Expr>,
        ctx: &mut TransformCtx<'_, 'a>,
    ) -> Output {
        let Some(binding) = self.binding else {
            return Output::Keep;
        };
        let parent = binding.parent;
        let init = ctx.in_scope(parent, |ctx| {
            let factory = ctx.helper_reference(HelperKind::ClassFields, parent);
            if let Some(decorators) = &self.decorators {
                let mode = index(self.mode, ctx);
                let decorators = decorators.init(ctx);
                ctx.call(
                    factory,
                    [mode, decorators].map(swc_next_ecma_ast::Argument::Expr),
                )
            } else if self.mode == 0 {
                ctx.call(factory, [])
            } else {
                let mode = index(self.mode, ctx);
                ctx.call(factory, [swc_next_ecma_ast::Argument::Expr(mode)])
            }
        });
        let source = ctx.current_scope();
        let applications = |ctx: &mut TransformCtx<'_, '_>| {
            self.decorators
                .map(|d| d.applications(&binding, source, ctx))
                .unwrap_or_default()
        };
        if class.class_type(ctx.ast) == ClassType::ClassDeclaration {
            let mut effects = ctx.in_scope(parent, applications);
            let value = ctx.in_scope(parent, |ctx| {
                if class.id(ctx.ast).is_none() {
                    let name = ctx.ast.add_utf8("default");
                    let name = ctx.add_node(|ast| {
                        ast.expr_string_literal(DUMMY_SP, name.into(), ast.empty_utf8())
                    });
                    let value = binding.call("finish", [Expr::Class(class), name], ctx);
                    std::mem::take(&mut effects).expression(value, &binding, ctx)
                } else {
                    binding.call("finish", [Expr::Class(class)], ctx)
                }
            });
            let stmt = ctx.binding_statement(
                swc_next_ecma_ast::VariableKind::Const,
                binding.id.identifier,
                Some(init),
            );
            return Output::declaration(class, stmt, value, effects, ctx);
        }
        let wrapper = ctx
            .semantic()
            .scope(ctx.current_scope())
            .parent
            .expect("class wrapper");
        let ancestors = ctx.ancestors().skip(1).collect::<Vec<_>>();
        let name = field_name
            .map(InferredName::Expr)
            .or_else(|| static_block::inferred_name(class, ancestors, parent, ctx))
            .map(|name| static_block::prepare_inferred_name(name, wrapper, ctx));
        let value = ctx.in_scope(wrapper, |ctx| {
            let Some(name) = name else {
                return binding.call("finish", [Expr::Class(class)], ctx);
            };
            let name = match name {
                InferredName::String(name) => {
                    ctx.add_node(|ast| ast.expr_string_literal(DUMMY_SP, name, ast.empty_utf8()))
                }
                InferredName::Expr(expr) => expr,
                InferredName::Computed { .. } => unreachable!(),
            };
            binding.call("finish", [Expr::Class(class), name], ctx)
        });
        let value = ctx.in_scope(wrapper, |ctx| {
            applications(ctx).expression(value, &binding, ctx)
        });
        Output::Expression(binding.finish(class, value, init, ctx))
    }
}

pub(super) fn enclosing_method(ctx: &TransformCtx<'_, '_>) -> Option<Function> {
    ctx.ancestors().find_map(|id| match ctx.ast.kind_data(id) {
        NodeKindData::Function(f) => Some(f),
        _ => None,
    })
}

fn prepend_keys(pending: &mut Vec<Expr>, last: Expr, ctx: &mut TransformCtx<'_, '_>) -> Expr {
    if pending.is_empty() {
        return last;
    }
    pending.push(last);
    static_block::sequence_or_single(std::mem::take(pending), ctx)
}
