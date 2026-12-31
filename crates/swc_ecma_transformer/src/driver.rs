//! Hook order is part of the transformer. Only the hooks for the current
//! node run, and skipping a rewrite leaves its children and scope intact.
use swc_next_ecma_ast::{
    ArrowFunctionExpression, AssignmentOperator, BlockStatement, CallExpression, CatchClause,
    ClassBody, Decl, ExportDefaultDeclarationKind, Expr, ExprData, FunctionBody, GetSpan,
    LogicalOperator, NodeId, NodeKindData, Program, StaticBlock, SwitchCase, TraverseAction,
    TraverseMut, TraverseMutCtx, TraverseMutWith, TsModuleBlock,
};
use swc_next_ecma_semantic::ScopeModel;

use crate::{
    Assumptions, Feature, MultiPassTransformer, TransformerOptions,
    context::{ContainerOwner, TransformCtx, TransformerState},
    plugins::{
        class::StaticBlocks, exponentiation, logical_assignment, nullish_coalescing,
        object_rest_spread, optional_catch_binding, optional_chaining, react,
    },
};

type Context<'c, 'a> = TraverseMutCtx<'c, 'a, TransformerState<'a>>;

pub(crate) struct Driver<'o> {
    options: &'o TransformerOptions,
    static_blocks: StaticBlocks,
    display_name: react::DisplayName,
    #[cfg(test)]
    visits: Vec<NodeId>,
}

impl<'o> Driver<'o> {
    pub(crate) fn new(options: &'o TransformerOptions) -> Self {
        Self {
            options,
            static_blocks: StaticBlocks::default(),
            display_name: react::DisplayName::new(options, options.filename.clone()),
            #[cfg(test)]
            visits: Vec::new(),
        }
    }

    pub(crate) fn transform<'a>(&mut self, input: MultiPassTransformer<'_, 'a>) -> ScopeModel<'a> {
        let MultiPassTransformer {
            ctx: ast,
            semantic,
            interner,
        } = input;
        let program = ast.root_program();
        let state = TransformerState::new(ScopeModel::new(semantic), interner);
        // SAFETY: The input owns the analyzed tree. All handles come from
        // this AST and the context registers new scopes and references.
        let mut ctx = TraverseMutCtx::new(unsafe { ast.ast_mut() }, state);
        let _ = program.traverse_mut_with(self, &mut ctx);
        TransformCtx::new(&mut ctx).finish();
        ctx.state.semantic
    }
}

impl<'a> TraverseMut<'a, TransformerState<'a>> for Driver<'_> {
    const VISIT_TS_TYPES: bool = false;

    fn enter_node(&mut self, node: NodeId, ctx: &mut Context<'_, 'a>) {
        #[cfg(test)]
        self.visits.push(node);
        ctx.state.path.push(node);
        if let Some(scope) = ctx.state.semantic.scope_of(node)
            && !matches!(ctx.ast.kind_data(node), NodeKindData::SwitchStatement(_))
        {
            ctx.state.scope_stack.push((ctx.state.path.len(), scope));
        }
    }

    fn exit_node(&mut self, node: NodeId, ctx: &mut Context<'_, 'a>) {
        if ctx
            .state
            .scope_stack
            .last()
            .is_some_and(|&(depth, _)| depth == ctx.state.path.len())
        {
            ctx.state.scope_stack.pop();
        }
        let popped = ctx.state.path.pop();
        debug_assert_eq!(popped, Some(node));
    }

    fn enter_switch_case(
        &mut self,
        _node: SwitchCase,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<SwitchCase> {
        // The discriminant evaluates outside the shared scope of the cases.
        if let Some(parent) = TransformCtx::new(ctx).parent()
            && let Some(scope) = ctx.state.semantic.scope_of(parent)
        {
            ctx.state.scope_stack.push((ctx.state.path.len(), scope));
        }
        TraverseAction::Continue
    }

    fn enter_catch_clause(
        &mut self,
        node: CatchClause,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<CatchClause> {
        if self.options.should_lower(Feature::OptionalCatchBinding) {
            optional_catch_binding::enter_catch_clause(node, &mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn enter_class_body(
        &mut self,
        node: ClassBody,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ClassBody> {
        let mut ctx = TransformCtx::new(ctx);
        if self.options.should_lower(Feature::StaticBlocks) {
            self.static_blocks.enter_class_body(node, &mut ctx);
        }
        ctx.container_flush(ContainerOwner::ClassBody(node));
        TraverseAction::Continue
    }

    fn exit_class_body(
        &mut self,
        node: ClassBody,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ClassBody> {
        TransformCtx::new(ctx).container_flush(ContainerOwner::ClassBody(node));
        TraverseAction::Continue
    }

    fn exit_decl(&mut self, node: Decl, ctx: &mut Context<'_, 'a>) -> TraverseAction<Decl> {
        if let Some(class) = node.as_class(ctx.ast) {
            let _ = self
                .static_blocks
                .exit_class(class, &mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn exit_export_default_declaration_kind(
        &mut self,
        node: ExportDefaultDeclarationKind,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ExportDefaultDeclarationKind> {
        // Default exports dispatch Class directly rather than through Decl.
        if let Some(class) = node.as_class(ctx.ast) {
            let _ = self
                .static_blocks
                .exit_class(class, &mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn enter_expr(&mut self, node: Expr, ctx: &mut Context<'_, 'a>) -> TraverseAction<Expr> {
        let mut ctx = TransformCtx::new(ctx);
        let may_capture = match ctx.ast.expr_data(node) {
            ExprData::AssignmentExpression(expr) => match expr.operator(ctx.ast) {
                AssignmentOperator::LogicalAndAssign
                | AssignmentOperator::LogicalOrAssign
                | AssignmentOperator::NullishAssign => {
                    self.options.should_lower(Feature::LogicalAssignment)
                }
                AssignmentOperator::ExponentAssign => {
                    self.options.should_lower(Feature::Exponentiation)
                }
                _ => false,
            },
            ExprData::LogicalExpression(expr) => {
                expr.operator(ctx.ast) == LogicalOperator::NullishCoalescing
                    && self.options.should_lower(Feature::NullishCoalescing)
            }
            ExprData::ChainExpression(_) | ExprData::UnaryExpression(_) => {
                self.options.should_lower(Feature::OptionalChaining)
                    && optional_chaining::chain(node, &ctx).is_some()
            }
            _ => false,
        };
        if may_capture && ctx.needs_local_temps() {
            return TraverseAction::ReplaceContinue(
                ctx.isolate_expression(node, node.span(ctx.ast)),
            );
        }
        TraverseAction::Continue
    }

    fn exit_expr(&mut self, node: Expr, ctx: &mut Context<'_, 'a>) -> TraverseAction<Expr> {
        let mut ctx = TransformCtx::new(ctx);
        if let Some(class) = node.as_class(ctx.ast) {
            return self.static_blocks.exit_class(class, &mut ctx);
        }
        // Children are complete. Later hooks consume the replacement root
        // directly, including a nullish expression produced by logical assignment.
        let mut result = node;
        if self.options.should_lower(Feature::OptionalChaining)
            && let Some(chain) = optional_chaining::chain(node, &ctx)
        {
            result = optional_chaining::lower(node, chain, self.options.assumptions, &mut ctx);
        }
        if let Some(assignment) = result.as_assignment_expression(ctx.ast)
            && self.options.should_lower(Feature::LogicalAssignment)
            && let Some(lowered) = logical_assignment::lower(assignment, &mut ctx)
        {
            result = lowered;
        }
        if let Some(logical) = result.as_logical_expression(ctx.ast)
            && self.options.should_lower(Feature::NullishCoalescing)
            && let Some(lowered) = nullish_coalescing::lower(
                logical,
                self.options
                    .assumptions
                    .contains(Assumptions::NO_DOCUMENT_ALL),
                &mut ctx,
            )
        {
            result = lowered;
        }
        if self.options.should_lower(Feature::Exponentiation)
            && let Some(lowered) = exponentiation::lower(result, &mut ctx)
        {
            result = lowered;
        }
        if let Some(object) = result.as_object_expression(ctx.ast)
            && self.options.should_lower(Feature::ObjectRestSpread)
            && let Some(lowered) = object_rest_spread::spread(
                object,
                self.options
                    .assumptions
                    .contains(Assumptions::SET_SPREAD_PROPERTIES),
                &mut ctx,
            )
        {
            result = lowered;
        }
        if result == node {
            TraverseAction::Continue
        } else {
            TraverseAction::ReplaceSkip(ctx.inherits_comments(result, node))
        }
    }

    fn exit_call_expression(
        &mut self,
        node: CallExpression,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<CallExpression> {
        self.display_name
            .exit_call_expression(node, &mut TransformCtx::new(ctx));
        TraverseAction::Continue
    }

    fn exit_program(
        &mut self,
        node: Program,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<Program> {
        let mut ctx = TransformCtx::new(ctx);
        ctx.inject_helpers(node);
        ctx.inject_statements_to(node.node_id());
        TraverseAction::Continue
    }

    fn exit_function_body(
        &mut self,
        node: FunctionBody,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<FunctionBody> {
        TransformCtx::new(ctx).inject_statements_to(node.node_id());
        TraverseAction::Continue
    }

    fn exit_arrow_function_expression(
        &mut self,
        node: ArrowFunctionExpression,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ArrowFunctionExpression> {
        TransformCtx::new(ctx).inject_statements_to(node.node_id());
        TraverseAction::Continue
    }

    fn exit_block_statement(
        &mut self,
        node: BlockStatement,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<BlockStatement> {
        TransformCtx::new(ctx).inject_statements_to(node.node_id());
        TraverseAction::Continue
    }

    fn exit_static_block(
        &mut self,
        node: StaticBlock,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<StaticBlock> {
        TransformCtx::new(ctx).inject_statements_to(node.node_id());
        TraverseAction::Continue
    }

    fn exit_switch_case(
        &mut self,
        node: SwitchCase,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<SwitchCase> {
        TransformCtx::new(ctx).inject_statements_to(node.node_id());
        TraverseAction::Continue
    }

    fn exit_ts_module_block(
        &mut self,
        node: TsModuleBlock,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<TsModuleBlock> {
        TransformCtx::new(ctx).inject_statements_to(node.node_id());
        TraverseAction::Continue
    }
}

#[cfg(test)]
mod tests {
    use rustc_hash::FxHashSet;
    use swc_next_allocator::Allocator;
    use swc_next_ecma_parser::{NoTokenParserConfig, Options, Parser};
    use swc_next_ecma_semantic::{AnalyzeOptions, analyze};

    use super::*;
    use crate::{FeatureSet, normalize::Normalizer};

    fn visits(source: &str, options: &TransformerOptions) -> Vec<NodeId> {
        let allocator = Allocator::default();
        let parsed =
            Parser::init(&allocator, source, Options::default(), NoTokenParserConfig).parse();
        assert!(parsed.diagnostics.is_empty());
        let mut ast = parsed.ast;
        assert!(Normalizer::prepare(&mut ast, options));
        let analyzed = analyze(&mut ast, AnalyzeOptions::default());
        assert!(analyzed.diagnostics.is_empty());
        let mut driver = Driver::new(options);
        driver.transform(MultiPassTransformer::new(analyzed.semantic));
        driver.visits
    }

    #[test]
    fn retained_expressions() {
        let options = TransformerOptions {
            supported: FeatureSet::from_edition(2019).unwrap(),
            ..Default::default()
        };
        let input = "getObj()[key()] ??= rhs()";
        let seen = visits(input, &options);
        assert_eq!(seen.len(), seen.iter().collect::<FxHashSet<_>>().len());
    }

    #[test]
    fn nested_classes() {
        let mut options = TransformerOptions::default();
        options.features.set(Feature::StaticBlocks, true);
        let mut expr = String::from("retained()");
        for _ in 0..8 {
            expr = format!("class {{ static {{ init() }} f() {{ return {expr} }} }}");
        }
        let seen = visits(&format!("const C = {expr}"), &options);
        assert_eq!(seen.len(), seen.iter().collect::<FxHashSet<_>>().len());
    }
}
