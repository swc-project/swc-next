//! Hook order is part of the transformer. Only the hooks for the current
//! node run, and skipping a rewrite leaves its children and scope intact.
use swc_next_ecma_ast::{
    ArrayPattern, ArrowFunctionExpression, AssignmentOperator, AwaitExpression, BindingProperty,
    BlockStatement, CallExpression, CatchClause, Class, ClassBody, Decl, DoWhileStatement,
    ExportDefaultDeclarationKind, Expr, ExprData, ForInStatement, ForOfStatement, ForStatement,
    FormalParameter, FormalParameterRest, FormalParameters, Function, FunctionBody, IfStatement,
    JsxClosingElement, JsxOpeningElement, LabeledStatement, LogicalOperator, MemberExpression,
    MethodDefinition, NewExpression, NodeId, NodeKindData, ObjectPattern, ObjectProperty, Program,
    PropertyDefinition, PropertyKey, ReturnStatement, SpreadElement, StaticBlock, Stmt, SwitchCase,
    SwitchStatement, TaggedTemplateExpression, TraverseAction, TraverseMut, TraverseMutCtx,
    TraverseMutWith, TsModuleBlock, VariableDeclaration, VariableDeclarator, WhileStatement,
    WithStatement,
};

use crate::{
    Assumptions, DecoratorOptions, Feature, FeatureSet, TransformInput, Transformer,
    TransformerOptions, TransformerReturn,
    context::{ContainerOwner, TransformCtx, TransformerState},
    features::ActiveFeatures,
    normalize::Syntax,
    plugins::{
        async_functions::AsyncFunctions,
        bigint,
        class::{self, Classes, Output as ClassOutput},
        define::Defines,
        explicit_resource_management::Resources,
        exponentiation, export_namespace_from, logical_assignment, nested_rest_binding,
        nullish_coalescing, object_rest_spread, optional_catch_binding, optional_chaining,
        polyfill, react, regexp, template_literal_revision,
        typescript::{self, Syntax as TsSyntax},
    },
};

type Context<'c, 'a> = TraverseMutCtx<'c, 'a, TransformerState<'a>>;

pub(crate) struct Driver<'o, 'a> {
    syntax: Syntax,
    options: &'o TransformerOptions,
    async_functions: AsyncFunctions,
    classes: Classes<'a>,
    default_class: Option<Decl>,
    pending_loop: Option<(NodeId, Stmt)>,
    defines: Option<Box<Defines<'o>>>,
    /// Reasons to enter expressions independently of operator lowering.
    inspect_expressions: bool,
    polyfills: Option<polyfill::Usage>,
    rest: object_rest_spread::Rest,
    homes: object_rest_spread::HomeObjects,
    resources: Option<Resources>,
    decorators: Option<DecoratorOptions>,
    react: Option<react::React<'o>>,
    typescript: Option<Box<typescript::TypeScript<'a>>>,
    #[cfg(test)]
    visits: Vec<NodeId>,
    #[cfg(test)]
    reanalyses: usize,
}

impl<'o, 'a> Driver<'o, 'a> {
    pub(crate) fn new(prepared: Transformer<'o>) -> Self {
        let Transformer { options, syntax } = prepared;
        Self {
            options,
            async_functions: AsyncFunctions::default(),
            classes: Classes::default(),
            default_class: None,
            pending_loop: None,
            defines: None,
            inspect_expressions: options.defines().is_some()
                || syntax.object_rest
                || (syntax.jsx && options.jsx.as_ref().is_some_and(|jsx| !jsx.preserve)),
            polyfills: options
                .polyfill
                .as_ref()
                .and_then(polyfill::PolyfillOptions::usage),
            rest: object_rest_spread::Rest::new(options),
            homes: object_rest_spread::HomeObjects::default(),
            // Even native `await using` participates in module suspension
            // and can require rewriting inside a lowered async function.
            resources: syntax
                .present
                .contains(Feature::ExplicitResourceManagement)
                .then(Resources::default),
            decorators: options.decorators.filter(|_| syntax.decorators),
            syntax,
            react: None,
            typescript: None,
            #[cfg(test)]
            visits: Vec::new(),
            #[cfg(test)]
            reanalyses: 0,
        }
    }

    fn finish_body(&mut self, owner: NodeId, ctx: &mut Context<'_, 'a>) {
        let mut ctx = TransformCtx::new(ctx);
        ctx.inject_statements_to(owner);
        if let Some(resources) = &mut self.resources {
            resources.exit_body(owner, &self.async_functions, &mut ctx);
        }
    }

    pub(crate) fn transform(&mut self, mut input: TransformInput<'_, 'a>) -> TransformerReturn
    where
        'a: 'o,
    {
        let (react, mut jsx) = react::React::prepare(self.options, &mut input);
        let dependencies = jsx.resolve(self.options, &input.semantic);
        self.react = react;
        self.typescript = self.options.typescript.as_ref().map(|settings| {
            Box::new(typescript::TypeScript::new(
                settings,
                self.syntax.typescript,
                &mut input,
                dependencies,
                self.decorators,
                self.options.defines().is_some(),
            ))
        });
        #[cfg(test)]
        {
            self.reanalyses = input.reanalyses;
        }
        let TransformInput {
            ctx: ast,
            semantic,
            used_names,
            ..
        } = input;
        let program = ast.root_program();
        let mut state = TransformerState::new(
            semantic,
            used_names,
            ActiveFeatures::new(self.options.lowering(), self.syntax.present),
            ast.is_ts(),
        );
        state.convert_modules =
            ast.is_module() && self.options.module.format != crate::ModuleFormat::Preserve;
        // SAFETY: The input owns the analyzed tree. All handles come from
        // this AST and the context registers new scopes and references.
        let mut ctx = TraverseMutCtx::new(unsafe { ast.ast_mut() }, state);
        // Reserve implicit names before any statement expansion allocates a UID.
        for name in jsx.roots.into_iter().flatten() {
            TransformCtx::new(&mut ctx).reserve_name(name);
        }
        if let Some(options) = self.options.defines() {
            self.defines = Some(Box::new(Defines::new(
                options,
                &mut TransformCtx::new(&mut ctx),
            )));
        }
        let _ = program.traverse_mut_with(self, &mut ctx);
        crate::module::convert(self.options, &jsx.imports, &mut ctx);
        jsx.preserve_header(program, ctx.ast);
        TransformCtx::new(&mut ctx).finish();
        TransformerReturn {
            diagnostics: ctx.state.diagnostics,
        }
    }
}

// Forward hooks owned solely by TypeScript. Keep shared hooks explicit
// below so their ordering relative to the other plug-ins stays visible.
macro_rules! typescript_entry {
    ($($hook:ident: $ty:ty $(=> $group:ident)?),* $(,)?) => {
        $(
            fn $hook(&mut self, node: $ty, ctx: &mut Context<'_, 'a>) -> TraverseAction<$ty> {
                if let Some(ts) = &mut self.typescript
                    $(&& self.syntax.typescript.intersects(TsSyntax::$group))?
                {
                    ts.with(ctx).$hook(node);
                }
                TraverseAction::Continue
            }
        )*
    };
}

impl<'a> TraverseMut<'a, TransformerState<'a>> for Driver<'_, 'a> {
    const VISIT_TS_TYPES: bool = false;

    // Declarations and static property names are handled by their owners.
    // A reference can also be an assignment target. Keep the full visit
    // whenever a hook can inspect it or its scope needs to change.
    #[inline(always)]
    fn skip_node(&self, node: NodeId, ctx: &Context<'_, 'a>) -> bool {
        let skip_reference = |id| {
            self.polyfills.is_none()
                && self.defines.is_none()
                && !ctx.state.is_adopting()
                && !self.classes.needs_reference(self.options)
                && !self.async_functions.needs_reference()
                && self
                    .typescript
                    .as_ref()
                    .is_none_or(|ts| !ts.needs_reference(id))
        };
        match ctx.ast.kind_data(node) {
            NodeKindData::BindingIdentifier(_) | NodeKindData::IdentifierName(_) => true,
            NodeKindData::IdentifierReference(_) => skip_reference(node),
            // In a.b both children can be inert while the whole expression
            // still has a precomputed const enum value.
            NodeKindData::MemberExpression(member) => {
                let object = member.object(ctx.ast);
                object.is_identifier_reference(ctx.ast)
                    && !member.computed(ctx.ast)
                    && member.property(ctx.ast).is_identifier_name(ctx.ast)
                    && skip_reference(object.node_id())
                    && self
                        .typescript
                        .as_ref()
                        .is_none_or(|ts| !ts.inlines_member(node))
            }
            _ => false,
        }
    }

    // These hooks surround every concrete and union node. Keep the common
    // path in the walker and handle scope adoption out of line.
    #[inline(always)]
    fn enter_node(&mut self, node: NodeId, ctx: &mut Context<'_, 'a>) {
        #[cfg(test)]
        self.visits.push(node);
        ctx.state.path.push(node);
        let scope = ctx
            .state
            .semantic
            .scope_of(node)
            .filter(|_| !matches!(ctx.ast.kind_data(node), NodeKindData::SwitchStatement(_)));
        ctx.state.enter_scope(node, scope);
        if let Some(ts) = &mut self.typescript {
            ts.with(ctx).bind_generated_reference(node);
        }
    }

    #[inline(always)]
    fn exit_node(&mut self, node: NodeId, ctx: &mut Context<'_, 'a>) {
        ctx.state.exit_scope();
        let popped = ctx.state.path.pop();
        debug_assert_eq!(popped, Some(node));
    }

    typescript_entry! {
        // Top-level imports may need elision even in a file with no TS declarations.
        enter_program: Program,
        enter_function_body: FunctionBody => STATEMENTS,
        enter_block_statement: BlockStatement => STATEMENTS,
        enter_static_block: StaticBlock => STATEMENTS,
        enter_switch_statement: SwitchStatement => STATEMENTS,
        enter_if_statement: IfStatement => STATEMENTS,
        enter_labeled_statement: LabeledStatement => STATEMENTS,
        enter_while_statement: WhileStatement => STATEMENTS,
        enter_do_while_statement: DoWhileStatement => STATEMENTS,
        enter_for_statement: ForStatement => STATEMENTS,
        enter_for_in_statement: ForInStatement => STATEMENTS,
        enter_for_of_statement: ForOfStatement => STATEMENTS,
        enter_with_statement: WithStatement => STATEMENTS,
        enter_jsx_opening_element: JsxOpeningElement,
        enter_jsx_closing_element: JsxClosingElement,
        enter_formal_parameter: FormalParameter,
        enter_formal_parameter_rest: FormalParameterRest,
        enter_variable_declaration: VariableDeclaration,
        enter_variable_declarator: VariableDeclarator,
        enter_method_definition: MethodDefinition,
        enter_property_definition: PropertyDefinition,
        enter_call_expression: CallExpression => TYPE_ARGUMENTS,
        enter_new_expression: NewExpression => TYPE_ARGUMENTS,
        enter_tagged_template_expression: TaggedTemplateExpression => TYPE_ARGUMENTS,
    }

    fn enter_property_key(
        &mut self,
        node: PropertyKey,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<PropertyKey> {
        if ctx.state.features.contains(Feature::BigInt)
            && let Some(key) = bigint::key(node, &mut TransformCtx::new(ctx))
        {
            return TraverseAction::ReplaceSkip(key);
        }
        TraverseAction::Continue
    }

    fn enter_spread_element(
        &mut self,
        _: SpreadElement,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<SpreadElement> {
        if let Some(usage) = &mut self.polyfills {
            usage.spread(&TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn exit_array_pattern(
        &mut self,
        node: ArrayPattern,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ArrayPattern> {
        if let Some(usage) = &mut self.polyfills {
            usage.iterators();
        }
        if ctx.state.features.contains(Feature::NestedRestBinding) {
            self.rest.exit_array_pattern(node, &TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn enter_object_pattern(
        &mut self,
        node: ObjectPattern,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ObjectPattern> {
        if let Some(usage) = &mut self.polyfills {
            usage.object_pattern(node, &TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn exit_object_pattern(
        &mut self,
        node: ObjectPattern,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ObjectPattern> {
        if self.syntax.object_rest && ctx.state.features.contains(Feature::ObjectRestSpread) {
            self.rest.exit_object_pattern(node, &TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn exit_variable_declarator(
        &mut self,
        node: swc_next_ecma_ast::VariableDeclarator,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<swc_next_ecma_ast::VariableDeclarator> {
        if let Some(usage) = &mut self.polyfills {
            usage.variable(node, &TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn exit_variable_declaration(
        &mut self,
        node: VariableDeclaration,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<VariableDeclaration> {
        if let Some(resources) = &mut self.resources {
            resources.declaration(
                node,
                self.options,
                &self.async_functions,
                &mut TransformCtx::new(ctx),
            );
        }
        if self.rest.has_patterns() {
            self.rest
                .exit_variable_declaration(node, &mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn exit_formal_parameters(
        &mut self,
        node: FormalParameters,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<FormalParameters> {
        let split_tail = ctx.state.features.contains(Feature::NestedRestBinding)
            && nested_rest_binding::in_parameters(node, ctx.ast);
        if split_tail || self.rest.has_parameters(node) {
            let mut ctx = TransformCtx::new(ctx);
            if let Some((init, copies)) = self.rest.exit_formal_parameters(node, &mut ctx) {
                self.async_functions
                    .initialize_parameters(node, init, copies, &mut ctx);
            }
        }
        TraverseAction::Continue
    }

    fn exit_catch_clause(
        &mut self,
        node: CatchClause,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<CatchClause> {
        if self.rest.has_patterns() {
            self.rest
                .exit_catch_clause(node, &mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn enter_await_expression(
        &mut self,
        node: AwaitExpression,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<AwaitExpression> {
        TransformCtx::new(ctx).observe_await(node);
        TraverseAction::Continue
    }

    fn exit_for_of_statement(
        &mut self,
        node: ForOfStatement,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ForOfStatement> {
        let is_await = node.r#await(ctx.ast);
        if let Some(usage) = &mut self.polyfills {
            usage.for_of(is_await);
        }
        if is_await {
            TransformCtx::new(ctx).observe_await(node);
        }
        if let Some(resources) = &mut self.resources {
            resources.exit_loop(node, &self.async_functions, &mut TransformCtx::new(ctx));
        }
        let mut ctx = TransformCtx::new(ctx);
        if is_await
            && let Some(replacement) =
                self.async_functions
                    .lower_loop(node, self.options, &self.rest, &mut ctx)
        {
            self.pending_loop = Some(replacement);
        } else if self.rest.has_patterns()
            && let Some((left, body, head)) = self.rest.exit_loop(
                node.left(ctx.ast),
                node.body(ctx.ast),
                Some(node.right(ctx.ast)),
                &mut ctx,
            )
        {
            node.set_left(ctx.ast, left);
            node.set_body(ctx.ast, body);
            self.pending_loop = head.map(|head| {
                head.preserve(Stmt::ForOfStatement(node), node.right(ctx.ast), &mut ctx)
            });
        }
        TraverseAction::Continue
    }

    fn exit_for_in_statement(
        &mut self,
        node: ForInStatement,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ForInStatement> {
        let mut ctx = TransformCtx::new(ctx);
        if self.rest.has_patterns()
            && let Some((left, body, head)) = self.rest.exit_loop(
                node.left(ctx.ast),
                node.body(ctx.ast),
                Some(node.right(ctx.ast)),
                &mut ctx,
            )
        {
            node.set_left(ctx.ast, left);
            node.set_body(ctx.ast, body);
            self.pending_loop = head.map(|head| {
                head.preserve(Stmt::ForInStatement(node), node.right(ctx.ast), &mut ctx)
            });
        }
        TraverseAction::Continue
    }

    fn exit_return_statement(
        &mut self,
        node: ReturnStatement,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ReturnStatement> {
        if ctx.state.features.contains(Feature::AsyncGenerators) {
            self.async_functions
                .exit_return_statement(node, &mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn enter_function(
        &mut self,
        node: Function,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<Function> {
        if let Some(ts) = &mut self.typescript {
            ts.with(ctx).enter_function(node);
        }
        if let Some(usage) = &mut self.polyfills {
            usage.function(node.r#async(ctx.ast));
        }
        const ASYNC: FeatureSet =
            FeatureSet::of(&[Feature::AsyncFunctions, Feature::AsyncGenerators]);
        if self.async_functions.has_frames() || ctx.state.features.intersects(ASYNC) {
            self.async_functions
                .enter_function(node, self.options, &mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn enter_arrow_function_expression(
        &mut self,
        node: ArrowFunctionExpression,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ArrowFunctionExpression> {
        if let Some(ts) = &mut self.typescript {
            ts.with(ctx).enter_arrow_function_expression(node);
        }
        if let Some(usage) = &mut self.polyfills {
            usage.function(node.r#async(ctx.ast));
        }
        if self.async_functions.has_frames() || ctx.state.features.contains(Feature::AsyncFunctions)
        {
            self.async_functions
                .enter_arrow(node, self.options, &mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    #[inline(always)]
    fn exit_member_expression(
        &mut self,
        node: MemberExpression,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<MemberExpression> {
        if ctx.state.features.contains(Feature::ObjectRestSpread)
            && node.object(ctx.ast).is_super(ctx.ast)
        {
            self.homes.record(&TransformCtx::new(ctx));
        }
        if let Some(usage) = &mut self.polyfills {
            usage.member(node, &TransformCtx::new(ctx));
        }
        if self.classes.has_active_members() {
            self.classes.member(node, &mut TransformCtx::new(ctx));
        }
        if self.async_functions.has_frames() {
            self.async_functions
                .exit_member_expression(node, &mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn exit_function(
        &mut self,
        node: Function,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<Function> {
        if let Some(ts) = &mut self.typescript {
            ts.with(ctx).exit_function(node);
        }
        if self.async_functions.has_frames() {
            self.async_functions
                .exit_function(node, &mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn exit_object_property(
        &mut self,
        node: ObjectProperty,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ObjectProperty> {
        if let Some(ts) = &mut self.typescript {
            ts.with(ctx).exit_object_property(node);
        }
        TraverseAction::Continue
    }

    fn exit_binding_property(
        &mut self,
        node: BindingProperty,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<BindingProperty> {
        if let Some(ts) = &mut self.typescript {
            ts.with(ctx).exit_binding_property(node);
        }
        TraverseAction::Continue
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
            ctx.state.push_scope(scope);
        }
        TraverseAction::Continue
    }

    fn enter_catch_clause(
        &mut self,
        node: CatchClause,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<CatchClause> {
        if let Some(ts) = &mut self.typescript {
            ts.with(ctx).enter_catch_clause(node);
        }
        if ctx.state.features.contains(Feature::OptionalCatchBinding) {
            optional_catch_binding::enter_catch_clause(node, &mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn enter_class(&mut self, node: Class, ctx: &mut Context<'_, 'a>) -> TraverseAction<Class> {
        if let Some(ts) = &mut self.typescript {
            ts.with(ctx).enter_class(node);
        }
        if node.declare(ctx.ast) {
            return TraverseAction::Skip;
        }
        if let Some(options) = self.decorators {
            let enum_types = self
                .typescript
                .as_ref()
                .and_then(|ts| ts.metadata_enums.as_ref());
            self.classes
                .enter_class(node, options, enum_types, &mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn enter_class_body(
        &mut self,
        node: ClassBody,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ClassBody> {
        let parent = TransformCtx::new(ctx).parent().expect("class body parent");
        let NodeKindData::Class(class) = ctx.ast.kind_data(parent) else {
            unreachable!("class body parent")
        };
        let parameters = self
            .typescript
            .as_mut()
            .filter(|_| {
                self.syntax
                    .typescript
                    .contains(TsSyntax::PARAMETER_PROPERTY)
            })
            .and_then(|ts| ts.with(ctx).lower_parameter_properties(class));
        let bindings = parameters
            .as_ref()
            .map_or(&[][..], |(_, bindings)| bindings.as_slice());
        let lowered = (ctx.state.features.intersects(class::FEATURES) || self.decorators.is_some())
            && self.classes.enter_class_body(
                class,
                bindings,
                self.options,
                &mut TransformCtx::new(ctx),
            );
        if !lowered
            && let Some((constructor, bindings)) = parameters
            && let Some(ts) = &mut self.typescript
        {
            ts.with(ctx)
                .assign_parameter_properties(class, constructor, &bindings);
        }
        TransformCtx::new(ctx).container_flush(ContainerOwner::ClassBody(node));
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

    fn exit_stmt(&mut self, node: Stmt, ctx: &mut Context<'_, 'a>) -> TraverseAction<Stmt> {
        if let Some(resources) = &mut self.resources
            && let Some(statement) =
                resources.exit_statement(node, &self.async_functions, &mut TransformCtx::new(ctx))
        {
            return TraverseAction::ReplaceSkip(statement);
        }
        if let Some(decl) = self.default_class.take() {
            debug_assert!(node.as_export_default_declaration(ctx.ast).is_some());
            return TraverseAction::ReplaceSkip(Stmt::Declaration(decl));
        }
        if let Some((target, replacement)) = self.pending_loop
            && node.node_id() == target
        {
            self.pending_loop = None;
            return TraverseAction::ReplaceSkip(replacement);
        }
        if ctx.state.features.contains(Feature::ExportNamespaceFrom)
            && let Some(export) = node.as_export_all_declaration(ctx.ast)
            && let Some(import) = export_namespace_from::lower(export, &mut TransformCtx::new(ctx))
        {
            return TraverseAction::ReplaceSkip(import);
        }
        TraverseAction::Continue
    }

    fn exit_decl(&mut self, node: Decl, ctx: &mut Context<'_, 'a>) -> TraverseAction<Decl> {
        if let Some(class) = node.as_class(ctx.ast)
            && let ClassOutput::Declaration(decl) =
                self.classes.exit_class(class, &mut TransformCtx::new(ctx))
        {
            return TraverseAction::ReplaceSkip(decl);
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
            match self.classes.exit_class(class, &mut TransformCtx::new(ctx)) {
                ClassOutput::Expression(expr) => {
                    return TraverseAction::ReplaceSkip(ExportDefaultDeclarationKind::Expr(expr));
                }
                ClassOutput::Declaration(decl) => self.default_class = Some(decl),
                ClassOutput::Keep => {}
            }
        }
        TraverseAction::Continue
    }

    fn enter_simple_assignment_target(
        &mut self,
        node: swc_next_ecma_ast::SimpleAssignmentTarget,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<swc_next_ecma_ast::SimpleAssignmentTarget> {
        if let Some(ts) = &mut self.typescript
            && self.syntax.typescript.intersects(TsSyntax::EXPRESSIONS)
            && let Some(replacement) = ts.with(ctx).enter_target(node)
        {
            return TraverseAction::ReplaceContinue(replacement);
        }
        TraverseAction::Continue
    }

    #[inline(always)]
    fn enter_expr(&mut self, node: Expr, ctx: &mut Context<'_, 'a>) -> TraverseAction<Expr> {
        if let Some(ts) = &mut self.typescript
            && self.syntax.typescript.intersects(TsSyntax::EXPRESSIONS)
            && let Some(inner) = ts.with(ctx).enter_expr(node)
        {
            return TraverseAction::ReplaceContinue(inner);
        }
        const TEMPORARIES: FeatureSet = FeatureSet::of(&[
            Feature::LogicalAssignment,
            Feature::NullishCoalescing,
            Feature::Exponentiation,
        ]);
        if !self.inspect_expressions && !ctx.state.features.intersects(TEMPORARIES) {
            return TraverseAction::Continue;
        }
        let mut ctx = TransformCtx::new(ctx);
        let needs_temps = |feature| ctx.active(feature) && ctx.needs_local_temps();
        let isolate = match ctx.ast.expr_data(node) {
            ExprData::JsxElement(_) | ExprData::JsxFragment(_) => {
                // JSX produces a call with unvisited attribute and child expressions.
                // Let the ordinary expression hooks process the call and its props.
                if let Some(react) = &mut self.react
                    && let Some(result) = react.enter_expr(node, &mut ctx)
                {
                    ctx.index_allocations();
                    return TraverseAction::ReplaceContinue(result);
                }
                return TraverseAction::Continue;
            }
            ExprData::IdentifierReference(_)
            | ExprData::MemberExpression(_)
            | ExprData::MetaProperty(_)
            | ExprData::ParenthesizedExpression(_)
            | ExprData::UnaryExpression(_) => {
                if let Some(defines) = &mut self.defines
                    && let Some(value) =
                        defines.enter_expr(node, self.typescript.is_some(), &mut ctx)
                {
                    // A define value is supplied in its final syntax.
                    return TraverseAction::ReplaceSkip(value);
                }
                return TraverseAction::Continue;
            }
            ExprData::AssignmentExpression(expr) => match expr.operator(ctx.ast) {
                AssignmentOperator::LogicalAndAssign
                | AssignmentOperator::LogicalOrAssign
                | AssignmentOperator::NullishAssign => needs_temps(Feature::LogicalAssignment),
                AssignmentOperator::Assign => {
                    self.syntax.object_rest
                        && !expr.left(ctx.ast).is_simple_assignment_target(ctx.ast)
                        && needs_temps(Feature::ObjectRestSpread)
                        && object_rest_spread::assignment_has_rest(expr, ctx.ast)
                }
                AssignmentOperator::ExponentAssign => needs_temps(Feature::Exponentiation),
                _ => false,
            },
            ExprData::LogicalExpression(expr) => {
                ctx.active(Feature::NullishCoalescing)
                    && expr.operator(ctx.ast) == LogicalOperator::NullishCoalescing
                    && ctx.needs_local_temps()
            }
            _ => return TraverseAction::Continue,
        };
        if isolate {
            return TraverseAction::ReplaceContinue(ctx.isolate_expression(node));
        }
        TraverseAction::Continue
    }

    #[inline(always)]
    fn exit_expr(&mut self, node: Expr, ctx: &mut Context<'_, 'a>) -> TraverseAction<Expr> {
        let mut ctx = TransformCtx::new(ctx);
        if let Some(usage) = &mut self.polyfills {
            usage.exit_expr(node, &ctx);
        }
        let result = match ctx.ast.expr_data(node) {
            ExprData::Class(class) => {
                return match self.classes.exit_class(class, &mut ctx) {
                    ClassOutput::Expression(expr) => TraverseAction::ReplaceSkip(expr),
                    ClassOutput::Keep => TraverseAction::Continue,
                    ClassOutput::Declaration(_) => {
                        unreachable!("class expression produced a declaration")
                    }
                };
            }
            ExprData::BigIntLiteral(literal) if ctx.active(Feature::BigInt) => {
                return TraverseAction::ReplaceSkip(bigint::lower(literal, &mut ctx));
            }
            ExprData::RegExpLiteral(literal) if self.syntax.lower_regexp => {
                return match regexp::lower(literal, self.options, &mut ctx) {
                    Some(expression) => TraverseAction::ReplaceSkip(expression),
                    None => TraverseAction::Continue,
                };
            }
            ExprData::BinaryExpression(_)
            | ExprData::IdentifierReference(_)
            | ExprData::MetaProperty(_)
            | ExprData::CallExpression(_)
                if self.classes.has_active_members()
                    && let Some(result) = self.classes.exit_expr(node, self.options, &mut ctx) =>
            {
                return TraverseAction::ReplaceSkip(result);
            }
            ExprData::IdentifierReference(_)
            | ExprData::MetaProperty(_)
            | ExprData::CallExpression(_)
            | ExprData::ThisExpression(_)
            | ExprData::YieldExpression(_)
            | ExprData::AwaitExpression(_)
                if self.async_functions.has_frames() =>
            {
                self.async_functions.exit_expr(node, &mut ctx)
            }
            ExprData::TaggedTemplateExpression(tagged)
                if ctx.active(Feature::TemplateLiteralRevision) =>
            {
                template_literal_revision::lower(tagged, self.options.assumptions, &mut ctx)
            }
            ExprData::ChainExpression(_) | ExprData::UnaryExpression(_)
                if let Some(chain) = optional_chaining::chain(node, &ctx)
                    && (self.classes.access.needs_chain(chain.node_id())
                        || ctx.active(Feature::OptionalChaining)) =>
            {
                // Lowering a private name may require guards even when the
                // platform supports optional chaining. Decide the scope here,
                // once we know whether this chain actually needs rewriting.
                Some(ctx.with_local_temps(node, |ctx| {
                    optional_chaining::lower(
                        node,
                        chain,
                        self.options.assumptions,
                        &mut self.classes.access,
                        ctx,
                    )
                }))
            }
            ExprData::AssignmentExpression(assignment)
                if ctx.active(Feature::LogicalAssignment)
                    && let Some(lowered) = logical_assignment::lower(assignment, &mut ctx) =>
            {
                Some(lowered)
            }
            ExprData::AssignmentExpression(assignment)
                if self.syntax.object_rest
                    && ctx.active(Feature::ObjectRestSpread)
                    && let Some(lowered) = self.rest.assignment(assignment, &mut ctx) =>
            {
                Some(lowered)
            }
            ExprData::BinaryExpression(_) | ExprData::AssignmentExpression(_)
                if ctx.active(Feature::Exponentiation) =>
            {
                exponentiation::lower(node, &mut ctx)
            }
            ExprData::ObjectExpression(object) if ctx.active(Feature::ObjectRestSpread) => {
                object_rest_spread::spread(object, &self.homes, self.options.assumptions, &mut ctx)
            }
            ExprData::LogicalExpression(_) if ctx.active(Feature::NullishCoalescing) => Some(node),
            _ => None,
        };
        let Some(mut result) = result else {
            return TraverseAction::Continue;
        };
        // Lowering `??=` exposes `??` at the same root. Its children have
        // already been visited, so only run the remaining expression hook.
        if ctx.active(Feature::NullishCoalescing)
            && let Some(logical) = result.as_logical_expression(ctx.ast)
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
        // Direct eval in a method can read super through the same home object.
        if ctx.state.features.contains(Feature::ObjectRestSpread)
            && !node.optional(ctx.ast)
            && let Some(id) = node.callee(ctx.ast).as_identifier_reference(ctx.ast)
            && ctx.ast.get_utf8(id.name(ctx.ast)) == "eval"
        {
            self.homes.record(&TransformCtx::new(ctx));
        }
        if let Some(react) = &self.react {
            react.exit_call_expression(node, &mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn exit_program(
        &mut self,
        node: Program,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<Program> {
        if let Some(react) = &mut self.react {
            react.exit_program(node, &mut TransformCtx::new(ctx));
        }
        let mut output = TransformCtx::new(ctx);
        output.inject_helpers(node);
        output.inject_statements_to(node.node_id());
        if let Some(ts) = &mut self.typescript {
            ts.with(ctx).exit_program(node);
        }
        if let Some(resources) = &mut self.resources {
            resources.exit_program(node, &self.async_functions, &mut TransformCtx::new(ctx));
        }
        if let Some(options) = &self.options.polyfill {
            polyfill::finish(
                options,
                self.polyfills.take(),
                node,
                &mut TransformCtx::new(ctx),
            );
        }
        TraverseAction::Continue
    }

    fn exit_function_body(
        &mut self,
        node: FunctionBody,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<FunctionBody> {
        self.finish_body(node.node_id(), ctx);
        TraverseAction::Continue
    }

    fn exit_arrow_function_expression(
        &mut self,
        node: ArrowFunctionExpression,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ArrowFunctionExpression> {
        TransformCtx::new(ctx).inject_statements_to(node.node_id());
        if self.async_functions.has_frames() {
            self.async_functions
                .exit_arrow(node, &mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn exit_block_statement(
        &mut self,
        node: BlockStatement,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<BlockStatement> {
        self.finish_body(node.node_id(), ctx);
        TraverseAction::Continue
    }

    fn exit_static_block(
        &mut self,
        node: StaticBlock,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<StaticBlock> {
        self.finish_body(node.node_id(), ctx);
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
        self.finish_body(node.node_id(), ctx);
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

    fn parse<'a>(
        allocator: &'a Allocator,
        source: &'a str,
        options: &TransformerOptions,
    ) -> swc_next_ecma_ast::AstCtx<'a> {
        let parser = Options {
            lang: if options.typescript.is_some() {
                swc_next_ecma_ast::Lang::Tsx
            } else {
                swc_next_ecma_ast::Lang::Js
            },
            source_type: swc_next_ecma_ast::SourceType::Module,
            ..Options::default()
        };
        let parsed = Parser::init(allocator, source, parser, NoTokenParserConfig).parse();
        assert!(parsed.diagnostics.is_empty());
        parsed.ast
    }

    fn visits(source: &str, options: &TransformerOptions) -> Vec<NodeId> {
        let allocator = Allocator::default();
        let mut ast = parse(&allocator, source, options);
        let prepared = Transformer::prepare(&mut ast, options).unwrap();
        let analyzed = analyze(&mut ast, AnalyzeOptions::default());
        assert!(analyzed.diagnostics.is_empty());
        let mut driver = Driver::new(prepared);
        driver.transform(TransformInput::new(analyzed.semantic));
        assert_eq!(driver.reanalyses, 0);
        driver.visits
    }

    #[test]
    fn file_features() {
        let allocator = Allocator::default();
        let options = TransformerOptions {
            supported: FeatureSet::from_edition(2019).unwrap(),
            ..Default::default()
        };
        // Two assignment nodes contribute different features.
        let mut ast = parse(&allocator, "x ??= y **= obj?.value", &options);
        let prepared = Transformer::prepare(&mut ast, &options).unwrap();
        let present = prepared.syntax.present;
        assert!(present.contains(Feature::Exponentiation));
        assert!(present.contains(Feature::LogicalAssignment));
        assert!(present.contains(Feature::OptionalChaining));
        assert!(!present.contains(Feature::NullishCoalescing));

        // The inner logical expression does not satisfy the guard for `??`.
        let mut ast = parse(&allocator, "a ?? (b && c)", &options);
        let prepared = Transformer::prepare(&mut ast, &options).unwrap();
        assert!(prepared.syntax.present.contains(Feature::NullishCoalescing));

        let mut ast = parse(&allocator, "x ** 2", &options);
        assert!(Transformer::prepare(&mut ast, &options).is_none());
    }

    #[test]
    fn typescript_features() {
        let allocator = Allocator::default();
        let options = TransformerOptions {
            typescript: Some(Default::default()),
            ..Default::default()
        };
        let syntax = |source| {
            let mut ast = parse(&allocator, source, &options);
            Transformer::prepare(&mut ast, &options)
                .unwrap()
                .syntax
                .typescript
        };

        let ordinary = syntax("enum A { X }");
        assert!(ordinary.contains(TsSyntax::ENUM));
        assert!(!ordinary.contains(TsSyntax::CONST_ENUM));

        let constant = syntax("const enum B { Y }");
        assert!(constant.contains(TsSyntax::CONST_ENUM));
        assert!(!constant.contains(TsSyntax::ENUM));

        let mixed = syntax("enum A { X } const enum B { Y = A.X }");
        assert!(mixed.contains(TsSyntax::ENUMS));

        let mixed = syntax("const enum B { Y } enum A { X = B.Y }");
        assert!(mixed.contains(TsSyntax::ENUMS));

        let namespace = syntax("namespace N { export const x = 1 }");
        assert!(namespace.contains(TsSyntax::NAMESPACE));
        assert!(!namespace.intersects(TsSyntax::ENUMS));

        let alias = syntax("import X = require('pkg')");
        assert!(alias.contains(TsSyntax::IMPORT_EQUALS));
        assert!(!alias.intersects(TsSyntax::ENUMS));

        let assertion = syntax("x!.y");
        assert!(!assertion.intersects(TsSyntax::EXPRESSIONS));

        let cast = syntax("x! as T");
        assert!(cast.contains(TsSyntax::EXPRESSION_WRAPPER));
    }

    #[test]
    fn non_null_assertions() {
        let allocator = Allocator::default();
        let options = TransformerOptions {
            typescript: Some(Default::default()),
            ..Default::default()
        };
        let prepare = |source, transform: &TransformerOptions| {
            let mut ast = parse(&allocator, source, &options);
            Transformer::prepare(&mut ast, transform);
            swc_next_ecma_codegen::generate(&ast, Default::default()).code
        };

        let output = prepare("(x!)! = y!", &options);
        assert_eq!(output.trim(), "x = y;");

        let output = prepare("!!x!!", &options);
        assert_eq!(output.trim(), "!!x;");

        let output = prepare("f()!.x!.y", &options);
        assert_eq!(output.trim(), "f().x.y;");

        let output = prepare("f(((a, b)!, c)!)", &options);
        assert_eq!(output.trim(), "f((a, b, c));");

        let preserve = TransformerOptions {
            supported: FeatureSet::from_edition(2015).unwrap(),
            ..Default::default()
        };
        let output = prepare("x!.y", &preserve);
        assert_eq!(output.trim(), "x!.y;");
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
    fn tsx() {
        let options = TransformerOptions {
            supported: FeatureSet::from_edition(2017).unwrap(),
            typescript: Some(Default::default()),
            jsx: Some(Default::default()),
            ..Default::default()
        };
        let input = "const view = <Card {...props} title={user?.name as string} />";
        let seen = visits(input, &options);
        assert_eq!(seen.len(), seen.iter().collect::<FxHashSet<_>>().len());
    }

    #[test]
    fn refresh() {
        let options = TransformerOptions {
            typescript: Some(Default::default()),
            jsx: Some(crate::JsxOptions {
                refresh: Some(Default::default()),
                ..Default::default()
            }),
            ..Default::default()
        };
        let input = "function render(value: string) { return <span>{value}</span> }";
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

        options.supported = FeatureSet::from_edition(2015).unwrap();
        let mut expr = String::from("source?.value");
        for _ in 0..8 {
            expr = format!("class {{ field = {expr}; static {{ check(this) }} }}");
        }
        let seen = visits(&format!("const C = {expr}"), &options);
        assert_eq!(seen.len(), seen.iter().collect::<FxHashSet<_>>().len());
    }
}
