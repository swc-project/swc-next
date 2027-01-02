/// SWC's `optional_chaining::Config`. All flags default to `false`.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq, Hash)]
pub struct Config {
    /// Assume values cannot be the special `document.all` object.
    pub no_document_all: bool,
    /// Assume property getters have no side effects.
    ///
    /// The singular spelling follows SWC's optional-chaining configuration.
    pub pure_getter: bool,
}

use crate::common::{build, resolver::context::Resolver};
use crate::es2022::temporary_vars::{
    ScopedVisitor, TempScope, TempVarVisitor, declare_inline_temps, visit_mut_temp_scopes,
};
use swc_next_ecma_ast::*;

/// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/optional_chaining_impl.rs#L13>.
pub(crate) fn optional_chaining_impl(ast: &mut Ast<'_>, resolver: &mut Resolver, options: Config) {
    let mut pass = OptionalChaining {
        ast,
        resolver,
        options,
        vars: Vec::new(),
        temp_scope: TempScope::default(),
    };
    pass.ast.root_program().visit_mut_with(&mut pass);
}

struct OptionalChaining<'a, 'ast> {
    ast: &'a mut Ast<'ast>,
    resolver: &'a mut Resolver,
    options: Config,
    vars: Vec<VariableDeclarator>,
    temp_scope: TempScope,
}

impl<'ast> ScopedVisitor<'ast> for OptionalChaining<'_, 'ast> {
    fn temp_scope(&mut self) -> &mut TempScope {
        &mut self.temp_scope
    }
}

impl<'ast> TempVarVisitor<'ast> for OptionalChaining<'_, 'ast> {
    fn temp_vars(&mut self) -> &mut Vec<VariableDeclarator> {
        &mut self.vars
    }
}

#[derive(Clone, Copy)]
enum Memo {
    Cache(BindingIdentifier),
    Raw(Expr),
}

impl Memo {
    fn into_expr(self, ast: &mut Ast<'_>, resolver: &mut Resolver) -> Expr {
        match self {
            Self::Cache(binding) => resolver.reference(ast, binding),
            Self::Raw(expression) => build::clone_expr(ast, resolver, expression),
        }
    }
}

enum Gathering {
    Member(MemberExpression, Option<Memo>),
    Call(CallExpression, Option<Memo>),
}

impl OptionalChaining<'_, '_> {
    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_compat_es2022/src/optional_chaining_impl.rs#L362>.
    fn memoize(&mut self, expression: Expr, call: bool) -> Memo {
        fn is_simple_member(ast: &Ast<'_>, expression: Expr) -> bool {
            match ast.expr_data(expression) {
                ExprData::IdentifierReference(_) | ExprData::ThisExpression(_) => true,
                ExprData::MemberExpression(member)
                    if !member.computed(ast)
                        && !member.optional(ast)
                        && !build::chain_part(ast, member.object(ast)) =>
                {
                    member.object(ast).is_super(ast) || is_simple_member(ast, member.object(ast))
                }
                _ => false,
            }
        }
        let resolved = expression
            .as_identifier_reference(self.ast)
            .is_some_and(|id| !self.resolver.is_unresolved(id.node_id()));
        if resolved || call && self.options.pure_getter && is_simple_member(self.ast, expression) {
            return Memo::Raw(expression);
        }
        let name = build::alias_ident_for(self.ast, expression, "_this");
        let binding = self.resolver.private_binding(self.ast, &name);
        self.vars.push(self.ast.variable_declarator(
            DUMMY_SP,
            BindingPattern::BindingIdentifier(binding),
            None,
            None,
            false,
        ));
        Memo::Cache(binding)
    }

    /// Next puts an optional chain around the full member/call spine; SWC puts
    /// `OptChainExpr` around each participating link. Plain accesses before the
    /// first optional operation are the base, rather than chain links.
    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_compat_es2022/src/optional_chaining_impl.rs#L175>.
    fn gather(&mut self, mut current: Expr) -> (Expr, Vec<Gathering>) {
        let mut chain = Vec::new();
        loop {
            let next = match self.ast.expr_data(current) {
                ExprData::MemberExpression(member) => {
                    let next = member.object(self.ast);
                    if member.computed(self.ast) {
                        let key = member.property(self.ast);
                        if let Some(key) = key.visit_mut_with(self) {
                            member.set_property(self.ast, key);
                        }
                    }
                    let memo = member.optional(self.ast).then(|| self.memoize(next, false));
                    chain.push(Gathering::Member(member, memo));
                    next
                }
                ExprData::CallExpression(call) => {
                    let next = call.callee(self.ast);
                    if let Some(arguments) = call.arguments(self.ast).visit_mut_with(self) {
                        call.set_arguments(self.ast, arguments);
                    }
                    let memo = call.optional(self.ast).then(|| self.memoize(next, true));
                    chain.push(Gathering::Call(call, memo));
                    next
                }
                _ => unreachable!("an optional chain has a member or call spine"),
            };
            if build::chain_part(self.ast, next) {
                current = next;
            } else {
                next.visit_mut_children_with(self);
                return (next, chain);
            }
        }
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_compat_es2022/src/optional_chaining_impl.rs#L235>.
    fn construct(&mut self, base: Expr, chain: Vec<Gathering>, delete: bool) -> Expr {
        let mut current = base;
        let mut conditionals = Vec::new();
        let mut receiver = None;
        for part in chain.into_iter().rev() {
            current = match part {
                Gathering::Member(member, None) => {
                    receiver = None;
                    self.ast.expr_member_expression(
                        member.span(self.ast),
                        current,
                        member.property(self.ast),
                        member.computed(self.ast),
                        false,
                    )
                }
                Gathering::Call(call, None) => {
                    receiver = None;
                    let built = self.ast.call_expression(
                        call.span(self.ast),
                        current,
                        call.type_arguments(self.ast),
                        call.arguments(self.ast),
                        false,
                    );
                    if call.pure(self.ast) {
                        built.set_pure(self.ast, true);
                    }
                    if call.noinline(self.ast) {
                        built.set_noinline(self.ast, true);
                    }
                    Expr::CallExpression(built)
                }
                Gathering::Member(member, Some(memo)) => {
                    let test = self.init_and_eq_null_or_undefined(memo, current);
                    conditionals.push(test);
                    receiver = Some(memo);
                    let object = memo.into_expr(self.ast, self.resolver);
                    self.ast.expr_member_expression(
                        member.span(self.ast),
                        object,
                        member.property(self.ast),
                        member.computed(self.ast),
                        false,
                    )
                }
                Gathering::Call(call, Some(memo)) => {
                    let mut arguments: Vec<_> = call
                        .arguments(self.ast)
                        .iter()
                        .map(|slot| self.ast.get_node_in_sub_range(slot))
                        .collect();
                    let method = if let Some(member) = current.as_member_expression(self.ast) {
                        if member.object(self.ast).is_super(self.ast) {
                            arguments
                                .insert(0, Argument::Expr(self.ast.expr_this_expression(DUMMY_SP)));
                        } else {
                            let this = receiver.unwrap_or_else(|| {
                                let object = member.object(self.ast);
                                let this = self.memoize(object, true);
                                if let Memo::Cache(binding) = this {
                                    let left = self.resolver.reference(self.ast, binding);
                                    let object = build::assign(self.ast, left, object);
                                    member.set_object(self.ast, object);
                                }
                                this
                            });
                            arguments
                                .insert(0, Argument::Expr(this.into_expr(self.ast, self.resolver)));
                        }
                        true
                    } else {
                        false
                    };
                    conditionals.push(self.init_and_eq_null_or_undefined(memo, current));
                    let callee = memo.into_expr(self.ast, self.resolver);
                    let callee = if method {
                        build::member(self.ast, callee, "call")
                    } else {
                        callee
                    };
                    let arguments = self.ast.add_sub_range(arguments);
                    receiver = None;
                    let built = self.ast.call_expression(
                        call.span(self.ast),
                        callee,
                        call.type_arguments(self.ast),
                        arguments,
                        false,
                    );
                    if call.pure(self.ast) {
                        built.set_pure(self.ast, true);
                    }
                    if call.noinline(self.ast) {
                        built.set_noinline(self.ast, true);
                    }
                    Expr::CallExpression(built)
                }
            };
        }
        if delete {
            current = self
                .ast
                .expr_unary_expression(DUMMY_SP, current, UnaryOperator::Delete);
        }
        for test in conditionals.into_iter().rev() {
            let consequent = if delete {
                self.ast.expr_boolean_literal(DUMMY_SP, true)
            } else {
                build::undefined(self.ast)
            };
            current = self
                .ast
                .expr_conditional_expression(DUMMY_SP, test, consequent, current);
        }
        current
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_compat_es2022/src/optional_chaining_impl.rs#L428>.
    fn init_and_eq_null_or_undefined(&mut self, memo: Memo, init: Expr) -> Expr {
        let left = match memo {
            Memo::Cache(binding) => {
                let left = self.resolver.reference(self.ast, binding);
                build::assign(self.ast, left, init)
            }
            Memo::Raw(_) => memo.into_expr(self.ast, self.resolver),
        };
        let null = self.ast.expr_null_literal(DUMMY_SP);
        let null_test = self.ast.expr_binary_expression(
            DUMMY_SP,
            left,
            null,
            if self.options.no_document_all {
                BinaryOperator::Equal
            } else {
                BinaryOperator::StrictEqual
            },
        );
        if self.options.no_document_all {
            return null_test;
        }
        let left = memo.into_expr(self.ast, self.resolver);
        let undefined = build::undefined(self.ast);
        let undefined_test =
            self.ast
                .expr_binary_expression(DUMMY_SP, left, undefined, BinaryOperator::StrictEqual);
        self.ast
            .expr_logical_expression(DUMMY_SP, null_test, undefined_test, LogicalOperator::Or)
    }

    /// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/optional_chaining_impl.rs#L117>.
    fn lower(&mut self, chain: ChainExpression, delete: bool) -> Expr {
        let (expr, vars) = self.collect_inline_temps(|visitor| {
            let (base, parts) = visitor.gather(chain.expression(visitor.ast));
            visitor.construct(base, parts, delete)
        });
        declare_inline_temps(self.ast, expr, vars)
    }
}

impl<'ast> VisitMut<'ast> for OptionalChaining<'_, 'ast> {
    const VISIT_TS_TYPES: bool = false;
    fn ast(&mut self) -> &mut Ast<'ast> {
        self.ast
    }

    visit_mut_temp_scopes!();

    /// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/optional_chaining_impl.rs#L64>.
    fn visit_mut_expr(&mut self, expression: Expr) -> Option<Expr> {
        if let Some(chain) = expression.as_chain_expression(self.ast) {
            return Some(self.lower(chain, false));
        }
        if let Some(unary) = expression.as_unary_expression(self.ast)
            && unary.operator(self.ast) == UnaryOperator::Delete
            && let Some(chain) = unary.argument(self.ast).as_chain_expression(self.ast)
        {
            return Some(self.lower(chain, true));
        }
        expression.visit_mut_children_with(self)
    }

    fn visit_mut_stmts(&mut self, statements: SubRange<Stmt>) -> Option<SubRange<Stmt>> {
        Some(self.visit_stmts_with_temps(statements))
    }

    fn visit_mut_arrow_function_body(
        &mut self,
        body: ArrowFunctionBody,
    ) -> Option<ArrowFunctionBody> {
        self.visit_arrow_body_with_temps(body)
    }
}

/// SWC's class-properties visitor uses the same optional-chain pass locally,
/// then takes its temporaries into the private-access visitor's variable list.
/// SWC: <https://github.com/swc-project/swc/blob/49957544a2049c4a57ff5ec7ff40387f0f3f7436/crates/swc_ecma_compat_es2022/src/class_properties/private_field.rs#L224>.
pub(crate) fn expression(
    ast: &mut Ast<'_>,
    resolver: &mut Resolver,
    options: Config,
    expression: Expr,
) -> (Expr, Vec<VariableDeclarator>) {
    let mut pass = OptionalChaining {
        ast,
        resolver,
        options,
        vars: Vec::new(),
        temp_scope: TempScope::default(),
    };
    let expression = expression.visit_mut_with(&mut pass).unwrap_or(expression);
    (expression, pass.vars)
}
