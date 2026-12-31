use swc_next_ecma_ast::{
    Argument, ArrayPattern, AssignmentOperator, BindingPattern, BindingProperty, DUMMY_SP, Expr,
    GetSpan, ObjectPattern, PropertyKey, SimpleAssignmentTarget, SubRange, VariableDeclarator,
    VariableKind,
};
use swc_next_ecma_semantic::SymbolFlags;

use super::{Rest, assignment_target};
use crate::context::{BoundIdentifier, HelperKind, TransformCtx};
use crate::{Feature, plugins::nested_rest_binding};

/// Declarations and assignment expressions must evaluate the same operations
/// in the same order. Only their binding and output forms differ.
enum Output<'a> {
    Declarations(VariableKind, &'a mut Vec<VariableDeclarator>),
    Assignments(&'a mut Vec<Expr>),
    Elements(Option<VariableKind>, &'a mut Vec<Option<BindingPattern>>),
}

impl Output<'_> {
    fn kind(&self) -> Option<VariableKind> {
        match self {
            Self::Declarations(kind, _) => Some(*kind),
            Self::Assignments(_) => None,
            Self::Elements(kind, _) => *kind,
        }
    }
}

pub(super) struct Lowerer<'v, 'c, 'a> {
    ctx: &'v mut TransformCtx<'c, 'a>,
    rest: &'v Rest,
    output: Output<'v>,
}

impl<'v, 'c, 'a> Lowerer<'v, 'c, 'a> {
    pub(super) fn declarations(
        ctx: &'v mut TransformCtx<'c, 'a>,
        rest: &'v Rest,
        kind: VariableKind,
        output: &'v mut Vec<VariableDeclarator>,
    ) -> Self {
        Self {
            ctx,
            rest,
            output: Output::Declarations(kind, output),
        }
    }

    pub(super) fn assignments(
        ctx: &'v mut TransformCtx<'c, 'a>,
        rest: &'v Rest,
        output: &'v mut Vec<Expr>,
    ) -> Self {
        Self {
            ctx,
            rest,
            output: Output::Assignments(output),
        }
    }

    pub(super) fn declare(&mut self, pattern: BindingPattern, init: Expr) {
        if !self.rest.contains(pattern) {
            self.emit(pattern, init);
            return;
        }
        if let Some(array) = pattern.as_array_pattern(self.ctx.ast) {
            self.array(array, init);
            return;
        }
        if let Some(object) = pattern.as_object_pattern(self.ctx.ast)
            && object.properties(self.ctx.ast).is_empty()
            && let Some(rest) = object.rest(self.ctx.ast)
        {
            self.copy_rest(rest.argument(self.ctx.ast), init, Vec::new());
            return;
        }
        let source = self.capture(init);
        self.unpack(pattern, source);
    }

    pub(super) fn capture(&mut self, init: Expr) -> BoundIdentifier {
        let (binding, target) = self.temporary("_obj");
        self.emit(target, init);
        binding
    }

    fn temporary(&mut self, base: &str) -> (BoundIdentifier, BindingPattern) {
        let ctx = &mut *self.ctx;
        let scope = ctx.current_scope();
        match self.output.kind() {
            None => {
                let id = ctx.generate_var(scope, base);
                let reference = id.reference_write(ctx, scope, DUMMY_SP);
                let target = SimpleAssignmentTarget::IdentifierReference(reference);
                (id, BindingPattern::SimpleAssignmentTarget(target))
            }
            Some(kind) => {
                let (scope, flags) = match kind {
                    VariableKind::Var => (
                        ctx.semantic().scope_hoist_target(scope),
                        SymbolFlags::FUNCTION_SCOPED_VAR,
                    ),
                    VariableKind::Let => (scope, SymbolFlags::BLOCK_SCOPED_VAR),
                    _ => (
                        scope,
                        SymbolFlags::BLOCK_SCOPED_VAR | SymbolFlags::CONST_VAR,
                    ),
                };
                let id = BoundIdentifier::named(ctx, scope, base, flags);
                (id, BindingPattern::BindingIdentifier(id.identifier))
            }
        }
    }

    fn emit(&mut self, pattern: BindingPattern, init: Expr) {
        match &mut self.output {
            Output::Declarations(_, decls) => {
                decls.push(self.ctx.add_node(|ast| {
                    ast.variable_declarator(pattern.span(ast), pattern, None, Some(init), false)
                }));
            }
            Output::Elements(_, elements) => {
                let default = self
                    .ctx
                    .add_node(|ast| ast.assignment_pattern(DUMMY_SP, pattern, init));
                elements.push(Some(BindingPattern::AssignmentPattern(default)));
            }
            Output::Assignments(effects) => {
                let left = assignment_target(pattern, self.ctx);
                effects.push(self.ctx.add_node(|ast| {
                    ast.expr_assignment_expression(
                        pattern.span(ast),
                        left,
                        init,
                        AssignmentOperator::Assign,
                    )
                }));
            }
        }
    }

    pub(super) fn unpack(&mut self, pattern: BindingPattern, source: BoundIdentifier) {
        if !self.rest.contains(pattern) {
            let value = source.read(self.ctx);
            self.emit(pattern, value);
        } else if let Some(object) = pattern.as_object_pattern(self.ctx.ast) {
            self.object(object, source);
        } else if let Some(array) = pattern.as_array_pattern(self.ctx.ast) {
            let value = source.read(self.ctx);
            self.array(array, value);
        }
    }

    /// Keep a default at its original position and defer only its binding.
    fn split(
        &mut self,
        pattern: BindingPattern,
    ) -> (BindingPattern, BindingPattern, BoundIdentifier) {
        let (temp, replacement) = self.temporary("_value");
        if let Some(default) = pattern.as_assignment_pattern(self.ctx.ast) {
            let nested = default.left(self.ctx.ast);
            default.set_left(self.ctx.ast, replacement);
            (pattern, nested, temp)
        } else {
            (replacement, pattern, temp)
        }
    }

    fn object(&mut self, object: ObjectPattern, source: BoundIdentifier) {
        let properties = object.properties(self.ctx.ast);
        let rest = object.rest(self.ctx.ast);
        let mut remaining = properties;
        let mut start = 0;
        let mut excluded = Vec::new();
        // Split at nested rest patterns, so their getters/defaults run before
        // evaluating the next sibling's key. Each property belongs to one group.
        for (index, slot) in properties.iter().enumerate() {
            let property = self.ctx.ast.get_node_in_sub_range(slot);
            if rest.is_some() {
                let key = self.excluded_key(property);
                excluded.push(Some(Argument::Expr(key)));
                if self.rest.prune_unused && self.unused(property) {
                    let mut suffix = remaining.split_off(index - start);
                    if !remaining.is_empty() {
                        self.object_group(object, start, remaining, source);
                    }
                    start = index + 1;
                    remaining = suffix.split_off(1);
                    continue;
                }
            }
            let value = property.value(self.ctx.ast);
            if !self.rest.contains(value) {
                continue;
            }
            let (replacement, nested, temp) = self.split(value);
            property.set_value(self.ctx.ast, replacement);
            property.set_shorthand(self.ctx.ast, false);
            let suffix = remaining.split_off(index + 1 - start);
            self.object_group(object, start, remaining, source);
            self.unpack(nested, temp);
            start = index + 1;
            remaining = suffix;
        }
        if !remaining.is_empty() {
            self.object_group(object, start, remaining, source);
        }
        if let Some(rest) = rest {
            let value = source.read(self.ctx);
            self.copy_rest(rest.argument(self.ctx.ast), value, excluded);
        }
    }

    /// Only a plain local binding can be dropped. Keys, defaults,
    /// assignment targets and externally visible bindings still have effects.
    fn unused(&self, property: BindingProperty) -> bool {
        let ctx = &*self.ctx;
        if property.computed(ctx.ast) || self.output.kind().is_none() {
            return false;
        }
        let Some(id) = property.value(ctx.ast).as_binding_identifier(ctx.ast) else {
            return false;
        };
        let model = ctx.semantic();
        let Some(symbol) = model.symbol_of(id.node_id()) else {
            return false;
        };
        model.uses(symbol).is_empty()
            && !model.symbol_flags(symbol).contains(SymbolFlags::EXPORTED)
            && (ctx.ast.is_module() || model.scope_of_symbol(symbol) != ctx.program_scope())
            && model.declaration_ids(symbol).nth(1).is_none()
    }

    fn object_group(
        &mut self,
        object: ObjectPattern,
        start: usize,
        properties: SubRange<BindingProperty>,
        source: BoundIdentifier,
    ) {
        let group = if start == 0 {
            object.set_rest(self.ctx.ast, None);
            object.set_properties(self.ctx.ast, properties);
            object
        } else {
            self.ctx
                .add_node(|ast| ast.object_pattern(DUMMY_SP, properties, None))
        };
        let value = source.read(self.ctx);
        self.emit(BindingPattern::ObjectPattern(group), value);
    }

    fn excluded_key(&mut self, property: BindingProperty) -> Expr {
        let ctx = &mut *self.ctx;
        let key = property.key(ctx.ast);
        if let Some(text) = ctx.static_key(key) {
            return ctx.add_node(|ast| ast.expr_string_literal(DUMMY_SP, text, ast.empty_utf8()));
        }
        // Do ToPropertyKey at the property itself. Hoisting a computed key
        // would move user code ahead of earlier reads and default values.
        let expression = key.as_expr(ctx.ast).expect("computed key");
        let scope = ctx.current_scope();
        let temp = ctx.generate_var(scope, "_key");
        let converted = ctx.call_to_property_key(expression, scope);
        let assign = temp.assign(ctx, scope, DUMMY_SP, converted);
        property.set_key(ctx.ast, PropertyKey::Expr(assign));
        property.set_computed(ctx.ast, true);
        temp.read(ctx)
    }

    fn copy_rest(&mut self, target: BindingPattern, source: Expr, excluded: Vec<Option<Argument>>) {
        let ctx = &mut *self.ctx;
        let keys = ctx.ast.add_sub_range(excluded);
        let keys = Argument::Expr(ctx.add_node(|ast| ast.expr_array_expression(DUMMY_SP, keys)));
        let helper = ctx.helper_reference(HelperKind::ObjectWithoutProperties, ctx.current_scope());
        let source = Argument::Expr(source);
        let value = if self.rest.no_symbols {
            let omit = ctx.add_node(|ast| ast.expr_boolean_literal(DUMMY_SP, true));
            ctx.call(helper, [source, keys, Argument::Expr(omit)])
        } else {
            ctx.call(helper, [source, keys])
        };
        self.emit(target, value);
    }

    /// A nested pattern must finish before the next iterator step, including
    /// closing the iterator on abrupt completion. Emit its operations as
    /// defaults for synthetic undefined elements between real iterator results.
    fn array(&mut self, array: ArrayPattern, mut value: Expr) {
        let elements = array.elements(self.ctx.ast);
        let mut output = Vec::with_capacity(elements.len());
        let mut gaps = Vec::new();
        for (index, slot) in elements.iter().enumerate() {
            let item = self.ctx.ast.get_node_in_sub_range(slot);
            let Some(element) = item.filter(|&p| self.rest.contains(p)) else {
                output.push(item);
                continue;
            };
            let (replacement, nested, temp) = self.split(element);
            output.push(Some(replacement));
            let start = output.len();
            let mut inner = Lowerer {
                ctx: self.ctx,
                rest: self.rest,
                output: Output::Elements(self.output.kind(), &mut output),
            };
            inner.unpack(nested, temp);
            gaps.resize(index, 0);
            gaps.push(output.len() - start);
        }
        if !gaps.is_empty() {
            let elements = self.ctx.ast.add_sub_range(output);
            array.set_elements(self.ctx.ast, elements);
            let gaps: Vec<_> = gaps
                .into_iter()
                .map(|count| {
                    let count = self
                        .ctx
                        .ast
                        .expr_numeric_literal(DUMMY_SP, count as f64, None);
                    Some(Argument::Expr(count))
                })
                .collect();
            let gaps = self.ctx.ast.add_sub_range(gaps);
            let gaps = self
                .ctx
                .add_node(|ast| ast.expr_array_expression(DUMMY_SP, gaps));
            let helper = self
                .ctx
                .helper_reference(HelperKind::IterableWithGaps, self.ctx.current_scope());
            value = self
                .ctx
                .call(helper, [Argument::Expr(value), Argument::Expr(gaps)]);
        }
        // An array rest binding runs only after iteration has completed.
        let split_tail = self.output.kind().is_some()
            && self.rest.patterns[&array.node_id()].contains(Feature::NestedRestBinding)
            && nested_rest_binding::in_array(array, self.ctx.ast);
        let nested = array.rest(self.ctx.ast).and_then(|rest| {
            let argument = rest.argument(self.ctx.ast);
            if !split_tail && !self.rest.contains(argument) {
                return None;
            }
            let (temp, replacement) = self.temporary("_tail");
            rest.set_argument(self.ctx.ast, replacement);
            Some((argument, temp))
        });
        self.emit(BindingPattern::ArrayPattern(array), value);
        if let Some((argument, temp)) = nested {
            self.unpack(argument, temp);
        }
    }
}
