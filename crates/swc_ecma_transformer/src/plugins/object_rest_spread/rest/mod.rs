//! Discover rest syntax from the actual pattern nodes. Mark only the path
//! back to the binding or assignment root. Sibling rests share that path.
use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    ArrayPattern, AssignmentExpression, AssignmentOperator, AssignmentTarget, AssignmentTargetData,
    Ast, BindingPattern, BindingPatternData, DUMMY_SP, Expr, GetSpan, NodeId, NodeKindData,
    ObjectPattern, SimpleAssignmentTarget, VariableDeclaration,
};

use crate::{
    Assumptions, Feature, FeatureSet, JsxRuntime, TransformerOptions, context::TransformCtx,
    plugins::nested_rest_binding,
};
use lower::Lowerer;

mod lower;
mod parameters;
mod statements;

pub(crate) struct Rest {
    patterns: FxHashMap<NodeId, FeatureSet>,
    pub(crate) isolated: bool,
    no_symbols: bool,
    prune_unused: bool,
}

impl Rest {
    pub(crate) fn new(options: &TransformerOptions) -> Self {
        // References introduced later by a define, JSX factory or emitted
        // type metadata are not visible in the input reference lists.
        let prune_unused = options.assumptions.contains(Assumptions::PURE_GETTERS)
            && options.define.is_none()
            && !options
                .jsx
                .as_ref()
                .is_some_and(|jsx| jsx.preserve || jsx.runtime == JsxRuntime::Classic)
            && !options
                .decorators
                .is_some_and(|decorators| decorators.metadata);
        Self {
            patterns: FxHashMap::default(),
            isolated: false,
            no_symbols: options
                .assumptions
                .contains(Assumptions::OBJECT_REST_NO_SYMBOLS),
            prune_unused,
        }
    }

    pub(crate) fn has_patterns(&self) -> bool {
        !self.patterns.is_empty()
    }

    pub(crate) fn exit_array_pattern(&mut self, node: ArrayPattern, ctx: &TransformCtx<'_, '_>) {
        if nested_rest_binding::in_array(node, ctx.ast) {
            self.mark_path(Feature::NestedRestBinding, ctx);
        }
    }

    pub(crate) fn exit_object_pattern(&mut self, node: ObjectPattern, ctx: &TransformCtx<'_, '_>) {
        if node.rest(ctx.ast).is_none() {
            return;
        }
        self.mark_path(Feature::ObjectRestSpread, ctx);
    }

    fn mark_path(&mut self, feature: Feature, ctx: &TransformCtx<'_, '_>) {
        // A direct eval may name any visible binding. Check once, and only
        // in files with rest patterns and the corresponding assumption.
        if self.prune_unused && self.patterns.is_empty() {
            self.prune_unused = !ctx
                .semantic()
                .reference_names()
                .iter()
                .any(|&name| ctx.ast.get_utf8(name) == "eval");
        }
        for id in ctx.ancestors() {
            match ctx.ast.kind_data(id) {
                NodeKindData::BindingProperty(_)
                | NodeKindData::FormalParameter(_)
                | NodeKindData::FormalParameterRest(_) => continue,
                NodeKindData::FormalParameters(_) => {
                    self.patterns.entry(id).or_default().insert(feature);
                    break;
                }
                NodeKindData::ObjectPattern(_)
                | NodeKindData::ArrayPattern(_)
                | NodeKindData::BindingRestElement(_)
                | NodeKindData::AssignmentPattern(_) => {
                    let features = self.patterns.entry(id).or_default();
                    if features.contains(feature) {
                        break;
                    }
                    features.insert(feature);
                }
                _ => break,
            }
        }
    }

    fn contains(&self, pattern: BindingPattern) -> bool {
        self.patterns.contains_key(&pattern.node_id())
    }

    // ES2015 already permits nested rest targets in assignments.
    fn needs_assignment(&self, pattern: BindingPattern) -> bool {
        self.patterns
            .get(&pattern.node_id())
            .is_some_and(|features| features.contains(Feature::ObjectRestSpread))
    }

    pub(crate) fn exit_variable_declaration(
        &self,
        node: VariableDeclaration,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        let declarators = node.declarators(ctx.ast);
        let Some(first) = declarators.iter().position(|slot| {
            let decl = ctx.ast.get_node_in_sub_range(slot);
            decl.init(ctx.ast).is_some() && self.contains(decl.id(ctx.ast))
        }) else {
            return;
        };
        if let Some(parent) = ctx.parent()
            && let NodeKindData::ExportNamedDeclaration(export) = ctx.ast.kind_data(parent)
        {
            ctx.separate_variable_export(export, node);
        }
        let mut lowered = Vec::with_capacity(declarators.len() + 2);
        lowered.extend(
            declarators
                .iter()
                .take(first)
                .map(|slot| ctx.ast.get_node_in_sub_range(slot)),
        );
        for slot in declarators.iter().skip(first) {
            let decl = ctx.ast.get_node_in_sub_range(slot);
            let pattern = decl.id(ctx.ast);
            if let Some(init) = decl.init(ctx.ast)
                && self.contains(pattern)
            {
                let mut lowerer =
                    Lowerer::declarations(ctx, self, node.kind(ctx.ast), &mut lowered);
                lowerer.declare(pattern, init);
            } else {
                lowered.push(decl);
            }
        }
        let lowered = ctx.ast.add_sub_range(lowered);
        node.set_declarators(ctx.ast, lowered);
    }

    pub(crate) fn assignment(
        &self,
        expr: AssignmentExpression,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<Expr> {
        if self.patterns.is_empty() || expr.operator(ctx.ast) != AssignmentOperator::Assign {
            return None;
        }
        let pattern = target_pattern(expr.left(ctx.ast), ctx.ast)?;
        if !self.needs_assignment(pattern) {
            return None;
        }
        let init = expr.right(ctx.ast);
        let mut effects = Vec::new();
        let mut lowerer = Lowerer::assignments(ctx, self, &mut effects);
        let source = lowerer.capture(init);
        lowerer.unpack(pattern, source);
        // A destructuring assignment evaluates to the original RHS, including
        // when a getter or target changed the binding that initially held it.
        effects.push(source.read(ctx));
        let effects = ctx.ast.add_sub_range(effects);
        Some(ctx.add_node(|ast| ast.expr_sequence_expression(expr.span(ast), effects)))
    }
}

fn target_pattern(target: AssignmentTarget, ast: &Ast<'_>) -> Option<BindingPattern> {
    match ast.assignment_target_data(target) {
        AssignmentTargetData::SimpleAssignmentTarget(_) => None,
        AssignmentTargetData::ObjectAssignmentTarget(pattern) => {
            Some(BindingPattern::ObjectPattern(pattern))
        }
        AssignmentTargetData::ArrayAssignmentTarget(pattern) => {
            Some(BindingPattern::ArrayPattern(pattern))
        }
    }
}

fn assignment_target(pattern: BindingPattern, ctx: &mut TransformCtx<'_, '_>) -> AssignmentTarget {
    match ctx.ast.binding_pattern_data(pattern) {
        BindingPatternData::SimpleAssignmentTarget(target) => {
            AssignmentTarget::SimpleAssignmentTarget(target)
        }
        BindingPatternData::ObjectPattern(pattern) => {
            AssignmentTarget::ObjectAssignmentTarget(pattern)
        }
        BindingPatternData::ArrayPattern(pattern) => {
            AssignmentTarget::ArrayAssignmentTarget(pattern)
        }
        BindingPatternData::BindingIdentifier(id) => {
            let name = id.name(ctx.ast);
            let reference = ctx.ast.identifier_reference(DUMMY_SP, name);
            let symbol = ctx.semantic().symbol_of(id.node_id());
            ctx.register_reference(
                ctx.current_scope(),
                reference,
                symbol,
                swc_next_ecma_semantic::ReferenceFlags::default().write_only(),
            );
            AssignmentTarget::SimpleAssignmentTarget(SimpleAssignmentTarget::IdentifierReference(
                reference,
            ))
        }
        _ => unreachable!("defaults and rest elements stay inside their enclosing pattern"),
    }
}

/// Parameter and field initializers may need an isolated temporary scope
/// before descent. Inspect only the pattern, never its keys or defaults.
pub(crate) fn assignment_has_rest(expr: AssignmentExpression, ast: &Ast<'_>) -> bool {
    fn contains(pattern: BindingPattern, ast: &Ast<'_>) -> bool {
        match ast.binding_pattern_data(pattern) {
            BindingPatternData::ObjectPattern(object) => {
                object.rest(ast).is_some()
                    || object
                        .properties(ast)
                        .iter()
                        .any(|slot| contains(ast.get_node_in_sub_range(slot).value(ast), ast))
            }
            BindingPatternData::ArrayPattern(array) => {
                array.elements(ast).iter().any(|slot| {
                    ast.get_node_in_sub_range(slot)
                        .is_some_and(|item| contains(item, ast))
                }) || array
                    .rest(ast)
                    .is_some_and(|rest| contains(rest.argument(ast), ast))
            }
            BindingPatternData::AssignmentPattern(default) => contains(default.left(ast), ast),
            _ => false,
        }
    }
    target_pattern(expr.left(ast), ast).is_some_and(|pattern| contains(pattern, ast))
}
