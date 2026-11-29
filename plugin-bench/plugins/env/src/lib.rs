use swc_next_plugin::{
    PluginContext, TransformPlugin,
    allocator::wtf8::Wtf8,
    ast::{
        Ast, AstUtf8, Expr, GetSpan, MemberExpression, TsAsExpression, TsInstantiationExpression,
        TsNonNullExpression, TsSatisfiesExpression, TsTypeAssertion, UnaryExpression,
        UnaryOperator, Visit, VisitWith,
    },
};

struct EnvPlugin;

#[derive(Clone, Copy)]
enum Replacement {
    Mode,
    Dev,
    PublicLabel,
}

fn static_key<'a>(ast: &Ast<'a>, member: MemberExpression) -> Option<&'a str> {
    if member.optional(ast) {
        return None;
    }
    let prop = member.property(ast);
    if member.computed(ast) {
        let string = prop.as_expr(ast)?.as_string_literal(ast)?;
        ast.get_wtf8(string.value(ast)).as_str()
    } else {
        let ident = prop.as_identifier_name(ast)?;
        Some(ast.get_utf8(ident.name(ast)))
    }
}

fn match_env(ast: &Ast<'_>, member: MemberExpression) -> Option<Replacement> {
    let replacement = match static_key(ast, member)? {
        "MODE" => Replacement::Mode,
        "DEV" => Replacement::Dev,
        "PUBLIC_LABEL" => Replacement::PublicLabel,
        _ => return None,
    };
    let env_member = member.object(ast).as_member_expression(ast)?;
    if static_key(ast, env_member) != Some("env") {
        return None;
    }
    let meta = env_member.object(ast).as_meta_property(ast)?;
    if ast.get_utf8(meta.meta(ast).name(ast)) == "import"
        && ast.get_utf8(meta.property(ast).name(ast)) == "meta"
    {
        Some(replacement)
    } else {
        None
    }
}

struct Finder<'ast, 'arena> {
    ast: &'ast Ast<'arena>,
    blocked: bool,
    matches: Vec<(Expr, Replacement)>,
}

impl<'arena> Visit<'arena> for Finder<'_, 'arena> {
    fn ast(&self) -> &Ast<'arena> {
        self.ast
    }

    fn visit_unary_expression(&mut self, node: UnaryExpression) {
        let prev = self.blocked;
        self.blocked = node.operator(self.ast) == UnaryOperator::Delete;
        node.argument(self.ast).visit_with(self);
        self.blocked = prev;
    }

    fn visit_ts_as_expression(&mut self, node: TsAsExpression) {
        let prev = self.blocked;
        self.blocked = true;
        node.expression(self.ast).visit_with(self);
        self.blocked = prev;
        node.type_annotation(self.ast).visit_with(self);
    }

    fn visit_ts_satisfies_expression(&mut self, node: TsSatisfiesExpression) {
        let prev = self.blocked;
        self.blocked = true;
        node.expression(self.ast).visit_with(self);
        self.blocked = prev;
        node.type_annotation(self.ast).visit_with(self);
    }

    fn visit_ts_type_assertion(&mut self, node: TsTypeAssertion) {
        let prev = self.blocked;
        self.blocked = true;
        node.expression(self.ast).visit_with(self);
        self.blocked = prev;
        node.type_annotation(self.ast).visit_with(self);
    }

    fn visit_ts_non_null_expression(&mut self, node: TsNonNullExpression) {
        let prev = self.blocked;
        self.blocked = true;
        node.expression(self.ast).visit_with(self);
        self.blocked = prev;
    }

    fn visit_ts_instantiation_expression(&mut self, node: TsInstantiationExpression) {
        let prev = self.blocked;
        self.blocked = true;
        node.expression(self.ast).visit_with(self);
        self.blocked = prev;
        node.type_arguments(self.ast).visit_with(self);
    }

    fn visit_expr(&mut self, expr: Expr) {
        let is_blocked = self.blocked;
        if let Some(paren) = expr.as_parenthesized_expression(self.ast) {
            paren.expression(self.ast).visit_with(self);
            return;
        }
        self.blocked = false;
        if !is_blocked
            && let Some(member) = expr.as_member_expression(self.ast)
            && let Some(replacement) = match_env(self.ast, member)
        {
            self.matches.push((expr, replacement));
            return;
        }
        expr.visit_children_with(self);
    }
}

impl TransformPlugin for EnvPlugin {
    fn transform(&self, ctx: &mut PluginContext<'_>) -> Result<(), String> {
        let matches = {
            let ast = ctx.ast();
            let mut finder = Finder {
                ast,
                blocked: false,
                matches: Vec::new(),
            };
            finder.visit_program(ast.root_program());
            finder.matches
        };

        if matches.is_empty() {
            return Ok(());
        }

        let count = matches.len() as u64;
        let ast = ctx.ast_mut();
        for (old, replacement) in matches {
            let span = old.span(ast);
            let new = match replacement {
                Replacement::Mode => {
                    let value = ast.add_wtf8(Wtf8::from_str("production"));
                    ast.expr_string_literal(span, value, AstUtf8::EMPTY)
                }
                Replacement::Dev => ast.expr_boolean_literal(span, false),
                Replacement::PublicLabel => {
                    let value = ast.add_wtf8(Wtf8::from_str("café 🧪"));
                    ast.expr_string_literal(span, value, AstUtf8::EMPTY)
                }
            };
            unsafe { ast.replace_data(old, new) };
        }
        ctx.record_edits(count);
        Ok(())
    }
}

#[cfg(not(target_family = "wasm"))]
swc_next_plugin::export_native_plugin!(EnvPlugin);

#[cfg(target_family = "wasm")]
swc_next_plugin::export_wasm_plugin!(EnvPlugin);
