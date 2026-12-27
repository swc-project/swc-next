//! SWC private-brand checks. Each class gets one syntax context for its brands.
use crate::common::{
    TraverseCtx, build as b, constructor::default_constructor, resolver::context::Resolver,
    var_declarations::VarDeclarationsStore,
};
use rustc_hash::FxHashSet;
use swc_next_ecma_ast::*;

pub(crate) struct PrivatePropertyInObjectPass {
    cls_stack: Vec<ClassData>,
    prepend_exprs_stack: Vec<Vec<Expr>>,
    injected_vars: FxHashSet<SymbolId>,
    vars: VarDeclarationsStore,
}
struct ClassData {
    ident: Option<BindingIdentifier>,
    scope: ScopeId,
    expression: bool,
    privates: FxHashSet<String>,
    methods: FxHashSet<String>,
    statics: FxHashSet<String>,
    names_used_for_brand_checks: FxHashSet<String>,
    vars: Vec<VariableDeclarator>,
    initializers: Vec<Expr>,
    constructor_exprs: Vec<Expr>,
}
impl PrivatePropertyInObjectPass {
    pub(crate) fn new() -> Self {
        Self {
            cls_stack: Vec::new(),
            prepend_exprs_stack: Vec::new(),
            injected_vars: FxHashSet::default(),
            vars: VarDeclarationsStore::default(),
        }
    }

    #[inline]
    pub(crate) fn enter_stmts(&mut self) {
        self.vars.record_entering_stmts();
    }

    #[inline]
    pub(crate) fn exit_stmts(&mut self, ast: &mut Ast<'_>, body: SubRange<Stmt>) -> SubRange<Stmt> {
        self.vars.insert_into_stmts(ast, body)
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transformer/src/es2022/private_property_in_object.rs#L163>.
    fn var_name_for_brand_check(
        &self,
        ast: &mut Ast<'_>,
        resolver: &mut Resolver,
        name: &str,
    ) -> SymbolId {
        let class = self.cls_stack.last().unwrap();
        let name = if !class.statics.contains(name) && class.methods.contains(name) {
            class.ident.map_or(name, |id| ast.get_utf8(id.name(ast)))
        } else {
            name
        };
        resolver.scoped_symbol(ast, class.scope, &format!("_brand_check_{name}"))
    }
    fn push_var(
        &mut self,
        ast: &mut Ast<'_>,
        resolver: &mut Resolver,
        binding: BindingIdentifier,
        init: Option<Expr>,
    ) {
        let class = self.cls_stack.last_mut().unwrap();
        let init = if class.expression {
            if let Some(init) = init {
                let reference = resolver.reference(ast, binding);
                class.initializers.push(b::assign(ast, reference, init));
            }
            None
        } else {
            init
        };
        class.vars.push(ast.variable_declarator(
            DUMMY_SP,
            BindingPattern::BindingIdentifier(binding),
            None,
            init,
            false,
        ));
    }
    fn wrap_default(&self, ast: &mut Ast<'_>, expression: Expr) -> Expr {
        if names(ast, expression, false).is_empty() {
            return expression;
        }
        let ret = ast.stmt_return_statement(DUMMY_SP, Some(expression));
        let body = ast.add_sub_range([ret]);
        let body = ast.function_body(DUMMY_SP, SubRange::empty(), body);
        let arrow = b::arrow(ast, [], ArrowFunctionBody::FunctionBody(body));
        b::call(ast, arrow, [], false)
    }
}

/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transformer/src/es2022/private_property_in_object.rs#L261>.
impl PrivatePropertyInObjectPass {
    #[inline]
    pub(crate) fn enter_class(
        &mut self,
        node: Class,
        ctx: &mut TraverseMutCtx<'_, '_, TraverseCtx<'_>>,
    ) {
        let mut class = ClassData {
            ident: node.id(ctx.ast),
            scope: ctx.state.resolver.fresh_scope(),
            expression: node.class_type(ctx.ast) == ClassType::ClassExpression,
            privates: FxHashSet::default(),
            methods: FxHashSet::default(),
            statics: FxHashSet::default(),
            names_used_for_brand_checks: names(ctx.ast, node.body(ctx.ast), true),
            vars: Vec::new(),
            initializers: Vec::new(),
            constructor_exprs: Vec::new(),
        };
        for slot in node.body(ctx.ast).body(ctx.ast).iter() {
            let member = ctx.ast.get_node_in_sub_range(slot);
            let (key, method, static_) = match ctx.ast.class_element_data(member) {
                ClassElementData::MethodDefinition(method) => {
                    (method.key(ctx.ast), true, method.r#static(ctx.ast))
                }
                ClassElementData::PropertyDefinition(prop) if !prop.accessor(ctx.ast) => {
                    (prop.key(ctx.ast), false, prop.r#static(ctx.ast))
                }
                _ => continue,
            };
            if let Some(name) = b::private_name(ctx.ast, key) {
                if method {
                    class.methods.insert(name.clone());
                }
                if static_ {
                    class.statics.insert(name.clone());
                }
                class.privates.insert(name);
            }
        }
        self.cls_stack.push(class);
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transformer/src/es2022/private_property_in_object.rs#L215>.
    #[inline]
    pub(crate) fn exit_class(
        &mut self,
        node: Class,
        ctx: &mut TraverseMutCtx<'_, '_, TraverseCtx<'_>>,
    ) {
        let class = self.cls_stack.pop().unwrap();
        if !class.constructor_exprs.is_empty() {
            let body = node.body(ctx.ast);
            let mut members: Vec<_> = body
                .body(ctx.ast)
                .iter()
                .map(|slot| ctx.ast.get_node_in_sub_range(slot))
                .collect();
            let constructor = members.iter().find_map(|member| {
                member
                    .as_method_definition(ctx.ast)
                    .filter(|method| method.kind(ctx.ast) == MethodDefinitionKind::Constructor)
            });
            let constructor = constructor.unwrap_or_else(|| {
                let method = default_constructor(
                    ctx.ast,
                    ctx.state.resolver,
                    node.super_class(ctx.ast).is_some(),
                );
                members.push(ClassElement::MethodDefinition(method));
                method
            });
            let function_body = constructor.value(ctx.ast).body(ctx.ast);
            let statements: Vec<_> = class
                .constructor_exprs
                .into_iter()
                .map(|expr| ctx.ast.stmt_expression_statement(DUMMY_SP, expr))
                .collect();
            let statements: Vec<_> = function_body
                .body(ctx.ast)
                .iter()
                .map(|slot| ctx.ast.get_node_in_sub_range(slot))
                .chain(statements)
                .collect();
            let statements = ctx.ast.add_sub_range(statements);
            function_body.set_body(ctx.ast, statements);
            let members = ctx.ast.add_sub_range(members);
            body.set_body(ctx.ast, members);
        }
        for variable in class.vars {
            self.vars.insert_var_declarator(variable);
        }
        if class.expression {
            self.prepend_exprs_stack
                .last_mut()
                .unwrap()
                .extend(class.initializers);
        }
    }

    #[inline]
    pub(crate) fn enter_assignment_pattern(
        &mut self,
        node: AssignmentPattern,
        ctx: &mut TraverseMutCtx<'_, '_, TraverseCtx<'_>>,
    ) {
        let right = self.wrap_default(ctx.ast, node.right(ctx.ast));
        node.set_right(ctx.ast, right);
    }

    #[inline]
    pub(crate) fn enter_formal_parameter(
        &mut self,
        node: FormalParameter,
        ctx: &mut TraverseMutCtx<'_, '_, TraverseCtx<'_>>,
    ) {
        if let Some(init) = node.initializer(ctx.ast) {
            let init = self.wrap_default(ctx.ast, init);
            node.set_initializer(ctx.ast, Some(init));
        }
    }

    #[inline]
    pub(crate) fn enter_expr(&mut self) {
        self.prepend_exprs_stack.push(Vec::new());
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transformer/src/es2022/private_property_in_object.rs#L350>.
    #[inline]
    pub(crate) fn exit_expr(
        &mut self,
        node: Expr,
        ctx: &mut TraverseMutCtx<'_, '_, TraverseCtx<'_>>,
    ) -> Option<Expr> {
        let mut prepend = self.prepend_exprs_stack.pop().unwrap();
        if !prepend.is_empty() {
            if let Some(sequence) = node.as_sequence_expression(ctx.ast) {
                prepend.extend(
                    sequence
                        .expressions(ctx.ast)
                        .iter()
                        .map(|slot| ctx.ast.get_node_in_sub_range(slot)),
                );
            } else {
                prepend.push(node);
            }
            return Some(b::sequence(ctx.ast, prepend));
        }
        let binary = node.as_binary_expression(ctx.ast)?;
        if binary.operator(ctx.ast) != BinaryOperator::In {
            return None;
        }
        let private = binary.left(ctx.ast).as_private_identifier(ctx.ast)?;
        let name = ctx.ast.get_utf8(private.name(ctx.ast)).to_owned();
        let class = self.cls_stack.last().unwrap();
        let method = class.methods.contains(&name);
        if class.statics.contains(&name)
            && method
            && let Some(ident) = class.ident
        {
            let left = ctx.state.resolver.reference(ctx.ast, ident);
            return Some(ctx.ast.expr_binary_expression(
                binary.span(ctx.ast),
                left,
                binary.right(ctx.ast),
                BinaryOperator::StrictEqual,
            ));
        }
        let brand = self.var_name_for_brand_check(ctx.ast, ctx.state.resolver, &name);
        if class.privates.contains(&name) && self.injected_vars.insert(brand) {
            let binding = ctx.state.resolver.binding(ctx.ast, brand);
            let weak_set = ctx
                .state
                .resolver
                .marked_reference(ctx.ast, "WeakSet", true);
            let init = Expr::NewExpression(ctx.ast.new_expression(
                DUMMY_SP,
                weak_set,
                None,
                SubRange::empty(),
                false,
            ));
            self.push_var(ctx.ast, ctx.state.resolver, binding, Some(init));
            if method {
                let object = ctx.state.resolver.symbol_reference(ctx.ast, brand);
                let callee = b::member(ctx.ast, object, "add");
                let this = ctx.ast.expr_this_expression(DUMMY_SP);
                let add = b::call(ctx.ast, callee, [this], false);
                self.cls_stack
                    .last_mut()
                    .unwrap()
                    .constructor_exprs
                    .push(add);
            }
        }
        let object = ctx.state.resolver.symbol_reference(ctx.ast, brand);
        let callee = b::member(ctx.ast, object, "has");
        Some(b::call(ctx.ast, callee, [binary.right(ctx.ast)], false))
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transformer/src/es2022/private_property_in_object.rs#L474>.
    #[inline]
    pub(crate) fn exit_property_definition(
        &mut self,
        node: PropertyDefinition,
        ctx: &mut TraverseMutCtx<'_, '_, TraverseCtx<'_>>,
    ) {
        let Some(name) = b::private_name(ctx.ast, node.key(ctx.ast)) else {
            return;
        };
        if node.accessor(ctx.ast)
            || !self
                .cls_stack
                .last()
                .unwrap()
                .names_used_for_brand_checks
                .contains(&name)
        {
            return;
        }
        let brand = self.var_name_for_brand_check(ctx.ast, ctx.state.resolver, &name);
        let object = ctx.state.resolver.symbol_reference(ctx.ast, brand);
        let callee = b::member(ctx.ast, object, "add");
        let this = ctx.ast.expr_this_expression(DUMMY_SP);
        let add = b::call(ctx.ast, callee, [this], false);
        let value = if let Some(value) = node.value(ctx.ast) {
            let tmp = ctx.state.resolver.private_binding(ctx.ast, "_tmp");
            self.push_var(ctx.ast, ctx.state.resolver, tmp, None);
            let reference = ctx.state.resolver.reference(ctx.ast, tmp);
            let assign = b::assign(ctx.ast, reference, value);
            let reference = ctx.state.resolver.reference(ctx.ast, tmp);
            b::sequence(ctx.ast, vec![assign, add, reference])
        } else {
            ctx.ast
                .expr_unary_expression(DUMMY_SP, add, UnaryOperator::Void)
        };
        node.set_value(ctx.ast, Some(value));
    }
}

/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transformer/src/es2022/private_property_in_object.rs#L622>.
struct ClassAnalyzer<'a, 'ast> {
    ast: &'a Ast<'ast>,
    brand_check_names: FxHashSet<String>,
    ignore_class: bool,
}
impl<'ast> Visit<'ast> for ClassAnalyzer<'_, 'ast> {
    const VISIT_TS_TYPES: bool = false;
    fn ast(&self) -> &Ast<'ast> {
        self.ast
    }
    fn visit_class(&mut self, node: Class) {
        if !self.ignore_class {
            node.visit_children_with(self);
        }
    }
    fn visit_binary_expression(&mut self, node: BinaryExpression) {
        node.visit_children_with(self);
        if node.operator(self.ast) == BinaryOperator::In
            && let Some(name) = node.left(self.ast).as_private_identifier(self.ast)
        {
            self.brand_check_names
                .insert(self.ast.get_utf8(name.name(self.ast)).to_owned());
        }
    }
}
fn names<'a, 'ast>(
    ast: &'a Ast<'ast>,
    node: impl VisitWith<'ast, ClassAnalyzer<'a, 'ast>>,
    ignore_class: bool,
) -> FxHashSet<String> {
    let mut finder = ClassAnalyzer {
        ast,
        brand_check_names: FxHashSet::default(),
        ignore_class,
    };
    // The class itself is the analysis root; only nested classes are skipped.
    node.visit_with(&mut finder);
    finder.brand_check_names
}
