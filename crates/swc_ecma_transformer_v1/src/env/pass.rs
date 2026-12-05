//! Compatibility pass assembly matching SWC's `swc_ecma_preset_env` pipeline.
//!
//! SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_preset_env/src/lib.rs#L44>.

use swc_next_ecma_ast::*;

use crate::{
    common::{TraverseCtx, resolver::context::AstFeatures},
    es2016::ExponentiationOperatorPass,
    es2017::AsyncToGeneratorPass,
    es2018::ObjectRestSpreadPass,
    es2019,
    es2020::{self, NullishCoalescingPass},
    es2021::LogicalAssignmentOperatorsPass,
    es2022::{self, PrivatePropertyInObjectPass},
    regexp::RegexpPass,
};

use super::EnvOptions;

fn filter_env_options(mut options: EnvOptions, features: AstFeatures) -> EnvOptions {
    if !features.contains(AstFeatures::CLASS) {
        options.es2022.class_fields_use_set = None;
        options.es2022.class_properties = None;
    }
    if !features.contains(AstFeatures::STATIC_BLOCK) {
        options.es2022.static_blocks = false;
    }
    if !features.contains(AstFeatures::PRIVATE_IN) {
        options.es2022.private_in_object = false;
    }
    if !features.contains(AstFeatures::LOGICAL_ASSIGNMENT) {
        options.es2021.logical_assignments = false;
    }
    if !features.contains(AstFeatures::OPTIONAL_CHAIN) {
        options.es2020.optional_chaining = None;
    }
    if !features.contains(AstFeatures::EXPORT_NS_FROM) {
        options.es2020.export_namespace_from = false;
    }
    if !features.contains(AstFeatures::NULLISH_COALESCING) {
        options.es2020.nullish_coalescing = None;
    }
    if !features.contains(AstFeatures::OPTIONAL_CATCH) {
        options.es2019.optional_catch_binding = false;
    }
    if !features.contains(AstFeatures::OBJECT_REST_SPREAD) {
        options.es2018.object_rest_spread = None;
    }
    if !features.contains(AstFeatures::ASYNC_FUNCTION) {
        options.es2017.async_to_generator = None;
        options.es2017.async_generator_functions = None;
    }
    if !features.contains(AstFeatures::EXPONENTIATION) {
        options.es2016.exponentiation = false;
    }
    if !features.contains(AstFeatures::REGEXP) {
        options.regexp = Default::default();
    }
    options
}

/// Runs ES2022–ES2016 and RegExp lowering in SWC's `preset_env` pass order:
/// standalone class/optional-chaining passes first, followed by a single composed
/// `TraverseMut` pass for all hook-based transforms.
///
/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_preset_env/src/lib.rs#L78>.
pub(crate) fn transform(
    ctx: &mut TraverseMutCtx<'_, '_, TraverseCtx<'_>>,
    options: EnvOptions,
) -> Vec<Diagnostic> {
    let options = filter_env_options(options, ctx.state.resolver.features());
    let diagnostics = es2022::transform_classes(ctx.ast, &mut ctx.state, options.es2022);

    if let Some(config) = options.es2020.optional_chaining {
        es2020::optional_chaining_impl(ctx.ast, ctx.state.resolver, config);
    }

    if options.es2020.export_namespace_from && ctx.ast.is_module() {
        es2020::export_namespace_from(ctx.ast, ctx.state.resolver);
    }

    if let Some(mut hooks) = EnvHookPass::new(options) {
        let program = ctx.ast.root_program();
        let _ = program.traverse_mut_with(&mut hooks, ctx);
    }

    diagnostics
}

/// Composed single-pass `TraverseMut` matching SWC's `swc_ecma_transformer::transform_hook`.
///
/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transformer/src/lib.rs#L40>.
struct EnvHookPass {
    private_in_object: Option<PrivatePropertyInObjectPass>,
    logical_assignments: Option<LogicalAssignmentOperatorsPass>,
    nullish_coalescing: Option<NullishCoalescingPass>,
    optional_catch_binding: bool,
    object_rest_spread: Option<ObjectRestSpreadPass>,
    async_to_generator: Option<AsyncToGeneratorPass>,
    exponentiation: Option<ExponentiationOperatorPass>,
    regexp: Option<RegexpPass>,
    var_declarations: bool,
}

impl EnvHookPass {
    fn new(options: EnvOptions) -> Option<Self> {
        let private_in_object = options
            .es2022
            .private_in_object
            .then(PrivatePropertyInObjectPass::new);
        let logical_assignments = options
            .es2021
            .logical_assignments
            .then_some(LogicalAssignmentOperatorsPass);
        let nullish_coalescing = options.es2020.nullish_coalescing.map(NullishCoalescingPass);
        let optional_catch_binding = options.es2019.optional_catch_binding;
        let object_rest_spread = options
            .es2018
            .object_rest_spread
            .map(ObjectRestSpreadPass::new);
        let async_to_generator = options
            .es2017
            .async_to_generator
            .or(options.es2017.async_generator_functions)
            .map(|config| {
                AsyncToGeneratorPass::new(options.es2017.async_to_generator.is_some(), config)
            });
        let exponentiation = options
            .es2016
            .exponentiation
            .then_some(ExponentiationOperatorPass);
        let regexp = options
            .regexp
            .is_enabled()
            .then(|| RegexpPass::new(options.regexp));

        let enabled = private_in_object.is_some()
            || logical_assignments.is_some()
            || nullish_coalescing.is_some()
            || optional_catch_binding
            || object_rest_spread.is_some()
            || async_to_generator.is_some()
            || exponentiation.is_some()
            || regexp.is_some();

        if !enabled {
            return None;
        }

        let var_declarations = logical_assignments.is_some()
            || nullish_coalescing.is_some()
            || object_rest_spread.is_some()
            || exponentiation.is_some();

        Some(Self {
            private_in_object,
            logical_assignments,
            nullish_coalescing,
            optional_catch_binding,
            object_rest_spread,
            async_to_generator,
            exponentiation,
            regexp,
            var_declarations,
        })
    }

    #[inline]
    fn has_stmt_vars(&self) -> bool {
        self.private_in_object.is_some() || self.var_declarations
    }

    #[inline]
    fn enter_stmts(&mut self, ctx: &mut TraverseMutCtx<'_, '_, TraverseCtx<'_>>) {
        if let Some(pass) = &mut self.private_in_object {
            pass.enter_stmts();
        }
        if self.var_declarations {
            ctx.state.var_declarations.record_entering_stmts();
        }
    }

    #[inline]
    fn exit_stmts(
        &mut self,
        ctx: &mut TraverseMutCtx<'_, '_, TraverseCtx<'_>>,
        mut body: SubRange<Stmt>,
    ) -> SubRange<Stmt> {
        if let Some(pass) = &mut self.private_in_object {
            body = pass.exit_stmts(ctx.ast, body);
        }
        if self.var_declarations {
            body = ctx.state.var_declarations.insert_into_stmts(ctx.ast, body);
        }
        body
    }
}

impl<'ast, 'r> TraverseMut<'ast, TraverseCtx<'r>> for EnvHookPass {
    const VISIT_TS_TYPES: bool = false;

    fn enter_program(
        &mut self,
        node: Program,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<Program> {
        if let Some(pass) = &mut self.object_rest_spread {
            pass.enter_program(node, ctx);
        }
        self.enter_stmts(ctx);
        TraverseAction::Continue
    }

    fn exit_program(
        &mut self,
        node: Program,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<Program> {
        if let Some(pass) = &mut self.object_rest_spread {
            pass.exit_program(node, ctx);
        }
        if self.has_stmt_vars() {
            let body = self.exit_stmts(ctx, node.body(ctx.ast));
            node.set_body(ctx.ast, body);
        }
        TraverseAction::Continue
    }

    fn enter_block_statement(
        &mut self,
        _: BlockStatement,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<BlockStatement> {
        self.enter_stmts(ctx);
        TraverseAction::Continue
    }

    fn exit_block_statement(
        &mut self,
        node: BlockStatement,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<BlockStatement> {
        if self.has_stmt_vars() {
            let body = self.exit_stmts(ctx, node.body(ctx.ast));
            node.set_body(ctx.ast, body);
        }
        TraverseAction::Continue
    }

    fn enter_function_body(
        &mut self,
        _: FunctionBody,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<FunctionBody> {
        self.enter_stmts(ctx);
        TraverseAction::Continue
    }

    fn exit_function_body(
        &mut self,
        node: FunctionBody,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<FunctionBody> {
        if self.has_stmt_vars() {
            let body = self.exit_stmts(ctx, node.body(ctx.ast));
            node.set_body(ctx.ast, body);
        }
        TraverseAction::Continue
    }

    fn enter_static_block(
        &mut self,
        _: StaticBlock,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<StaticBlock> {
        self.enter_stmts(ctx);
        TraverseAction::Continue
    }

    fn exit_static_block(
        &mut self,
        node: StaticBlock,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<StaticBlock> {
        if self.has_stmt_vars() {
            let body = self.exit_stmts(ctx, node.body(ctx.ast));
            node.set_body(ctx.ast, body);
        }
        TraverseAction::Continue
    }

    fn enter_switch_case(
        &mut self,
        node: SwitchCase,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<SwitchCase> {
        if !self.has_stmt_vars() {
            return TraverseAction::Continue;
        }
        // The case test precedes the statement-list hook in SWC.
        let test = node.test(ctx.ast).traverse_mut_with(self, ctx);
        match test {
            TraverseAction::ReplaceContinue(test) | TraverseAction::ReplaceSkip(test) => {
                node.set_test(ctx.ast, test);
            }
            TraverseAction::ReplaceStop(test) => {
                node.set_test(ctx.ast, test);
                return TraverseAction::Stop;
            }
            TraverseAction::Stop => return TraverseAction::Stop,
            _ => {}
        }
        self.enter_stmts(ctx);
        let statements = node.consequent(ctx.ast);
        let action = statements.traverse_mut_with(self, ctx);
        let body = self.exit_stmts(ctx, statements);
        node.set_consequent(ctx.ast, body);
        if matches!(action, TraverseAction::Stop) {
            TraverseAction::Stop
        } else {
            TraverseAction::Skip
        }
    }

    fn enter_arrow_function_body(
        &mut self,
        node: ArrowFunctionBody,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<ArrowFunctionBody> {
        if !self.var_declarations {
            return TraverseAction::Continue;
        }
        let Some(expression) = node.as_expr(ctx.ast) else {
            return TraverseAction::Continue;
        };
        // A replacement can bypass the union's exit hook, so close the scope
        // before returning the replacement to the arrow's body slot.
        ctx.state.var_declarations.record_entering_stmts();
        let action = expression.traverse_mut_with(self, ctx);
        let expression = match action {
            TraverseAction::ReplaceContinue(node)
            | TraverseAction::ReplaceSkip(node)
            | TraverseAction::ReplaceStop(node) => node,
            _ => expression,
        };
        let body = if let Some(declaration) = ctx.state.var_declarations.get_var_statement(ctx.ast)
        {
            let result = ctx.ast.stmt_return_statement(DUMMY_SP, Some(expression));
            let statements = ctx.ast.add_sub_range([declaration, result]);
            ArrowFunctionBody::FunctionBody(ctx.ast.function_body(
                DUMMY_SP,
                SubRange::empty(),
                statements,
            ))
        } else {
            ArrowFunctionBody::Expr(expression)
        };
        match action {
            TraverseAction::Stop | TraverseAction::ReplaceStop(_) => {
                TraverseAction::ReplaceStop(body)
            }
            _ => TraverseAction::ReplaceSkip(body),
        }
    }

    fn enter_class(
        &mut self,
        node: Class,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<Class> {
        if let Some(pass) = &mut self.private_in_object {
            pass.enter_class(node, ctx);
        }
        if let Some(pass) = &mut self.async_to_generator {
            pass.enter_class(node, ctx);
        }
        TraverseAction::Continue
    }

    fn exit_class(
        &mut self,
        node: Class,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<Class> {
        if let Some(pass) = &mut self.private_in_object {
            pass.exit_class(node, ctx);
        }
        TraverseAction::Continue
    }

    fn enter_function(
        &mut self,
        node: Function,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<Function> {
        if let Some(pass) = &mut self.async_to_generator {
            pass.enter_function(node, ctx);
        }
        TraverseAction::Continue
    }

    fn exit_function(
        &mut self,
        node: Function,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<Function> {
        if let Some(pass) = &mut self.object_rest_spread {
            pass.exit_function(node, ctx);
        }
        if let Some(pass) = &mut self.async_to_generator {
            pass.exit_function(node, ctx);
        }
        TraverseAction::Continue
    }

    fn enter_arrow_function_expression(
        &mut self,
        node: ArrowFunctionExpression,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<ArrowFunctionExpression> {
        if let Some(pass) = &mut self.async_to_generator {
            pass.enter_arrow_function_expression(node, ctx);
        }
        TraverseAction::Continue
    }

    fn exit_arrow_function_expression(
        &mut self,
        node: ArrowFunctionExpression,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<ArrowFunctionExpression> {
        if let Some(pass) = &mut self.object_rest_spread {
            pass.exit_arrow_function_expression(node, ctx);
        }
        if let Some(pass) = &mut self.async_to_generator {
            pass.exit_arrow_function_expression(node, ctx);
        }
        if self.var_declarations {
            node.set_expression(ctx.ast, node.body(ctx.ast).is_expr(ctx.ast));
        }
        TraverseAction::Continue
    }

    fn enter_catch_clause(
        &mut self,
        node: CatchClause,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<CatchClause> {
        if self.optional_catch_binding {
            es2019::optional_catch_binding(node, ctx);
        }
        TraverseAction::Continue
    }

    fn exit_catch_clause(
        &mut self,
        node: CatchClause,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<CatchClause> {
        if let Some(pass) = &mut self.object_rest_spread {
            pass.exit_catch_clause(node, ctx);
        }
        TraverseAction::Continue
    }

    fn enter_assignment_pattern(
        &mut self,
        node: AssignmentPattern,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<AssignmentPattern> {
        if let Some(pass) = &mut self.private_in_object {
            pass.enter_assignment_pattern(node, ctx);
        }
        TraverseAction::Continue
    }

    fn enter_formal_parameter(
        &mut self,
        node: FormalParameter,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<FormalParameter> {
        if let Some(pass) = &mut self.private_in_object {
            pass.enter_formal_parameter(node, ctx);
        }
        TraverseAction::Continue
    }

    fn exit_variable_declaration(
        &mut self,
        node: VariableDeclaration,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<VariableDeclaration> {
        if let Some(pass) = &mut self.object_rest_spread {
            pass.exit_variable_declaration(node, ctx);
        }
        TraverseAction::Continue
    }

    fn exit_for_in_statement(
        &mut self,
        node: ForInStatement,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<ForInStatement> {
        if let Some(pass) = &mut self.object_rest_spread {
            pass.exit_for_in_statement(node, ctx);
        }
        TraverseAction::Continue
    }

    fn exit_for_of_statement(
        &mut self,
        node: ForOfStatement,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<ForOfStatement> {
        if let Some(pass) = &mut self.object_rest_spread {
            pass.exit_for_of_statement(node, ctx);
        }
        TraverseAction::Continue
    }

    fn exit_property_definition(
        &mut self,
        node: PropertyDefinition,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<PropertyDefinition> {
        if let Some(pass) = &mut self.private_in_object {
            pass.exit_property_definition(node, ctx);
        }
        TraverseAction::Continue
    }

    fn enter_super(
        &mut self,
        _: Super,
        _: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<Super> {
        if let Some(pass) = &mut self.async_to_generator {
            pass.enter_super();
        }
        TraverseAction::Continue
    }

    fn enter_stmt(
        &mut self,
        node: Stmt,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<Stmt> {
        if let Some(pass) = &mut self.async_to_generator
            && let Some(replacement) = pass.enter_stmt(node, ctx)
        {
            return TraverseAction::ReplaceContinue(replacement);
        }
        TraverseAction::Continue
    }

    fn exit_stmt(
        &mut self,
        node: Stmt,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<Stmt> {
        if let Some(pass) = &mut self.async_to_generator
            && let Some(replacement) = pass.exit_stmt(node, ctx)
        {
            return TraverseAction::ReplaceSkip(replacement);
        }
        TraverseAction::Continue
    }

    fn enter_expr(
        &mut self,
        node: Expr,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<Expr> {
        let mut current = node;
        let mut replaced = false;
        if let Some(pass) = &mut self.logical_assignments
            && let Some(next) = pass.enter_expr(current, ctx)
        {
            current = next;
            replaced = true;
        }
        if let Some(pass) = &mut self.nullish_coalescing
            && let Some(next) = pass.enter_expr(current, ctx)
        {
            current = next;
            replaced = true;
        }
        if let Some(pass) = &mut self.exponentiation
            && let Some(next) = pass.enter_expr(current, ctx)
        {
            current = next;
            replaced = true;
        }
        if let Some(pass) = &self.regexp
            && let Some(next) = pass.enter_expr(current, ctx)
        {
            current = next;
            replaced = true;
        }
        if replaced {
            return TraverseAction::ReplaceContinue(current);
        }
        if let Some(pass) = &mut self.private_in_object {
            pass.enter_expr();
        }
        TraverseAction::Continue
    }

    fn exit_expr(
        &mut self,
        node: Expr,
        ctx: &mut TraverseMutCtx<'_, 'ast, TraverseCtx<'r>>,
    ) -> TraverseAction<Expr> {
        let mut current = node;
        let mut replaced = false;
        if let Some(pass) = &mut self.private_in_object
            && let Some(next) = pass.exit_expr(current, ctx)
        {
            current = next;
            replaced = true;
        }
        if let Some(pass) = &mut self.object_rest_spread
            && let Some(next) = pass.exit_expr(current, ctx)
        {
            current = next;
            replaced = true;
        }
        if let Some(pass) = &mut self.async_to_generator
            && let Some(next) = pass.exit_expr(current, ctx)
        {
            current = next;
            replaced = true;
        }
        if replaced {
            TraverseAction::ReplaceSkip(current)
        } else {
            TraverseAction::Continue
        }
    }
}

#[cfg(test)]
mod tests {
    use swc_next::js::{JsTransformApiOptions, transformer::transform_js_v1};

    fn transform_code(source: &str) -> String {
        let options: JsTransformApiOptions = serde_json::from_str(
            r#"{
                "transformer": {
                    "target": "es2015",
                    "features": {
                        "class-properties": false,
                        "dotall-regex": true
                    }
                }
            }"#,
        )
        .unwrap();
        let output = transform_js_v1(source, options);
        assert!(output.diagnostics.is_empty());
        output.code
    }

    #[test]
    fn composed_env_hooks() {
        let output = transform_code("a ??= b;");
        assert!(!output.contains("??=") && !output.contains("??"));

        let output = transform_code("const f = () => (a.b ??= c);");
        assert!(output.contains("var ") && output.contains("return "));

        let output = transform_code("const f = () => class { #x; m(o) { return #x in o; } };");
        assert!(output.starts_with("var _brand_check_x"));
        assert!(output.contains("=> ("));

        let output = transform_code("class C { #x; m(o) { return (#x in o) ?? (a ** b); } }");
        assert!(output.contains("_brand_check_x.has(o)"));
        assert!(output.contains("Math.pow(a, b)"));
        assert!(!output.contains("??"));

        let output =
            transform_code("async function f(a) { try { return { ...a?.b ?? /x/s }; } catch {} }");
        assert!(output.contains("_async_to_generator"));
        assert!(output.contains("_object_spread"));
        assert!(output.contains("RegExp(\"x\", \"s\")"));
        assert!(output.contains("catch (unused)"));
        assert!(!output.contains("?.") && !output.contains("??"));
    }
}
