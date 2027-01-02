use swc_next_ecma_ast::{
    BindingIdentifier, DUMMY_SP, Expr, ExprData, ForStatement, ForStatementLeft, Function, GetSpan,
    IdentifierReference, ImportExpression, JsxElementName, JsxMemberExpressionObject, NodeId,
    NodeKind, NodeKindData, Program, SimpleAssignmentTarget, StaticBlock, Stmt, TraverseAction,
    TraverseMut,
};

use super::{
    Context, ImportInterop, ModuleFormat,
    record::{Module, Value},
};
use crate::context::{HelperKind, TransformCtx, TransformerState};

impl<'a> TraverseMut<'a, TransformerState<'a>> for Module<'a> {
    const VISIT_TS_TYPES: bool = false;

    fn enter_node(&mut self, node: NodeId, ctx: &mut Context<'_, 'a>) {
        ctx.state.path.push(node);
    }

    fn exit_node(&mut self, node: NodeId, ctx: &mut Context<'_, 'a>) {
        let current = ctx.state.path.pop();
        debug_assert_eq!(current, Some(node));
    }

    fn enter_program(&mut self, _: Program, ctx: &mut Context<'_, 'a>) -> TraverseAction<Program> {
        if self.system.is_some() || !self.imports.is_empty() || !self.renamed.is_empty() {
            return TraverseAction::Continue;
        }
        // The kind column includes generated expressions and detached nodes,
        // including erased types. Accumulate both flags in one vectorizable scan.
        let mut has_this = false;
        let mut has_import_or_meta = false;
        for &kind in ctx.ast.node_kinds() {
            has_this |= kind == NodeKind::ThisExpression;
            has_import_or_meta |= kind == NodeKind::ImportExpression;
            has_import_or_meta |= kind == NodeKind::MetaProperty;
        }
        self.only_module_this = !has_import_or_meta;
        if has_this || has_import_or_meta {
            TraverseAction::Continue
        } else {
            TraverseAction::Skip
        }
    }

    fn enter_function(&mut self, _: Function, _: &mut Context<'_, 'a>) -> TraverseAction<Function> {
        self.enter_receiver()
    }

    fn enter_static_block(
        &mut self,
        _: StaticBlock,
        _: &mut Context<'_, 'a>,
    ) -> TraverseAction<StaticBlock> {
        self.enter_receiver()
    }

    fn exit_binding_identifier(
        &mut self,
        node: BindingIdentifier,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<BindingIdentifier> {
        if !self.renamed.is_empty()
            && let Some(symbol) = ctx.state.semantic.symbol_of(node.node_id())
            && let Some(&name) = self.renamed.get(&symbol)
        {
            node.set_name(ctx.ast, name);
            expand_shorthand(&mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn exit_identifier_reference(
        &mut self,
        node: IdentifierReference,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<IdentifierReference> {
        if !self.renamed.is_empty()
            && let Some(symbol) = TransformCtx::new(ctx).reference_symbol(node.node_id())
            && let Some(&name) = self.renamed.get(&symbol)
        {
            node.set_name(ctx.ast, name);
            expand_shorthand(&mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn exit_jsx_element_name(
        &mut self,
        node: JsxElementName,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<JsxElementName> {
        if let Some(id) = node.as_jsx_identifier(ctx.ast)
            && let Some(member) = self.jsx_member(id, &mut TransformCtx::new(ctx))
        {
            return TraverseAction::ReplaceSkip(JsxElementName::JsxMemberExpression(member));
        }
        TraverseAction::Continue
    }

    fn exit_jsx_member_expression_object(
        &mut self,
        node: JsxMemberExpressionObject,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<JsxMemberExpressionObject> {
        if let Some(id) = node.as_jsx_identifier(ctx.ast)
            && let Some(member) = self.jsx_member(id, &mut TransformCtx::new(ctx))
        {
            return TraverseAction::ReplaceSkip(JsxMemberExpressionObject::JsxMemberExpression(
                member,
            ));
        }
        TraverseAction::Continue
    }

    fn exit_simple_assignment_target(
        &mut self,
        node: SimpleAssignmentTarget,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<SimpleAssignmentTarget> {
        if let Some(system) = &mut self.system {
            let mut ctx = TransformCtx::new(ctx);
            if let Some(target) = system.write_target(node, &mut ctx) {
                expand_shorthand(&mut ctx);
                return TraverseAction::ReplaceSkip(target);
            }
        }
        TraverseAction::Continue
    }

    fn exit_for_statement_left(
        &mut self,
        node: ForStatementLeft,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ForStatementLeft> {
        if let Some(system) = &mut self.system
            && let Some(target) = system.for_left(node, &mut TransformCtx::new(ctx))
        {
            return TraverseAction::ReplaceSkip(target);
        }
        TraverseAction::Continue
    }

    fn exit_for_statement(
        &mut self,
        node: ForStatement,
        ctx: &mut Context<'_, 'a>,
    ) -> TraverseAction<ForStatement> {
        if let Some(system) = &mut self.system {
            system.for_init(node, &mut TransformCtx::new(ctx));
        }
        TraverseAction::Continue
    }

    fn exit_stmt(&mut self, node: Stmt, ctx: &mut Context<'_, 'a>) -> TraverseAction<Stmt> {
        if let Some(system) = &mut self.system {
            let mut ctx = TransformCtx::new(ctx);
            if let Some(value) = system.variable_statement(node, &mut ctx) {
                return TraverseAction::ReplaceSkip(value);
            }
        }
        TraverseAction::Continue
    }

    fn exit_expr(&mut self, node: Expr, ctx: &mut Context<'_, 'a>) -> TraverseAction<Expr> {
        let mut ctx = TransformCtx::new(ctx);
        if let Some(system) = &mut self.system
            && let Some(value) = system.expression(node, &mut ctx)
        {
            return TraverseAction::ReplaceSkip(ctx.inherits_comments(value, node));
        }
        let result = match ctx.ast.expr_data(node) {
            ExprData::IdentifierReference(id) if !self.imports.is_empty() => {
                let Some(import) = ctx
                    .reference_symbol(id.node_id())
                    .and_then(|id| self.imports.get(&id))
                    .copied()
                else {
                    return TraverseAction::Continue;
                };
                expand_shorthand(&mut ctx);
                let read = self.read(Value::Import(import), &mut ctx);
                if read.as_member_expression(ctx.ast).is_some() && ctx.is_callee() {
                    let zero = ctx.ast.expr_numeric_literal(DUMMY_SP, 0., None);
                    let items = ctx.ast.add_sub_range([zero, read]);
                    ctx.ast.expr_sequence_expression(node.span(ctx.ast), items)
                } else {
                    read
                }
            }
            ExprData::ThisExpression(_) if ctx.receiver_path().next().is_none() => ctx.undefined(),
            ExprData::ImportExpression(import)
                if import.sync(ctx.ast)
                    || !self.options.preserve_dynamic_import
                        && self.options.format != ModuleFormat::Umd =>
            {
                self.dynamic(import, &mut ctx)
            }
            ExprData::MetaProperty(meta)
                if !self.options.preserve_import_meta
                    && ctx.ast.get_utf8(meta.meta(ctx.ast).name(ctx.ast)) == "import" =>
            {
                self.ensure_helpers(&mut ctx);
                let name = *self
                    .meta
                    .get_or_insert_with(|| ctx.generate_name("_meta", 2));
                ctx.read(name)
            }
            _ => return TraverseAction::Continue,
        };
        let value = ctx.inherits_comments(result, node);
        TraverseAction::ReplaceSkip(value)
    }
}

pub(super) fn expand_shorthand(ctx: &mut TransformCtx<'_, '_>) {
    let parent = ctx
        .ancestors()
        .skip(1)
        .find(|&node| !matches!(ctx.ast.kind_data(node), NodeKindData::AssignmentPattern(_)));
    match parent.map(|node| ctx.ast.kind_data(node)) {
        Some(NodeKindData::ObjectProperty(prop)) => prop.set_shorthand(ctx.ast, false),
        Some(NodeKindData::BindingProperty(prop)) => prop.set_shorthand(ctx.ast, false),
        _ => {}
    }
}

impl<'a> Module<'a> {
    // Only arrows inherit `this` from the enclosing function or module.
    // A new receiver cuts off the search for module-level `this`.
    fn enter_receiver<T>(&self) -> TraverseAction<T> {
        if self.only_module_this {
            TraverseAction::Skip
        } else {
            TraverseAction::Continue
        }
    }

    fn dynamic(&mut self, import: ImportExpression, ctx: &mut TransformCtx<'_, 'a>) -> Expr {
        let source = import.source(ctx.ast);
        if import.sync(ctx.ast) {
            if self.options.format != ModuleFormat::CommonJs
                && let Some(source) = source.as_string_literal(ctx.ast)
            {
                let index = self.request(source, swc_next_ecma_ast::SubRange::empty(), ctx);
                let request = &mut self.requests[index];
                request.use_raw();
                let name = if request.interop.wraps() {
                    *request
                        .raw
                        .get_or_insert_with(|| ctx.generate_name("_raw", 2))
                } else {
                    request.binding
                };
                return ctx.read(name);
            }
            let load = ctx.ident("require");
            return ctx.invoke(load, [source]);
        }
        let loader = *self
            .loader
            .get_or_insert_with(|| ctx.generate_name("_require", 2));
        let load = ctx.read(loader);
        self.ensure_helpers(ctx);
        let helper = self.helper(HelperKind::DynamicImport, ctx);
        let interop = ctx.string(match self.options.interop {
            ImportInterop::Babel => "babel",
            ImportInterop::Node => "node",
            ImportInterop::None => "none",
        });
        let amd = ctx
            .ast
            .expr_boolean_literal(DUMMY_SP, self.options.format == ModuleFormat::Amd);
        let options = import.options(ctx.ast);
        ctx.invoke(
            helper,
            [load, source, interop, amd].into_iter().chain(options),
        )
    }
}
