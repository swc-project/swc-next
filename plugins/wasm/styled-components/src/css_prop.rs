use std::collections::BTreeMap;

use convert_case::{Case, Casing};
use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_ecma_ast::*;
use swc_next_ecma_semantic::Semantic;

use crate::{
    bindings::{Bindings, Import},
    transform::{call, member, string},
};

pub fn process<'a>(
    ast: &mut Ast<'a>,
    bindings: &mut Bindings<'a>,
    semantic: &Semantic<'a>,
    scope: ScopeId,
) {
    let program = ast.root_program();
    let mut pass = CssProp {
        ast,
        bindings,
        semantic,
        scope,
        used: FxHashSet::default(),
        suffixes: FxHashMap::default(),
        import: None,
        after: BTreeMap::new(),
        tail: Vec::new(),
        before: Vec::new(),
        deferred: false,
        in_field: false,
    };
    let mut body = Vec::new();
    let input = program.body(pass.ast);
    for slot in input.iter() {
        let stmt = pass.ast.get_node_in_sub_range(slot);
        pass.visit_top_level(stmt, &mut body);
    }
    if pass.after.is_empty() && pass.tail.is_empty() && body.len() == input.len() {
        return;
    }
    let ast = pass.ast;
    let mut output = Vec::new();
    if let Some(name) = pass.import {
        let local = ast.binding_identifier(DUMMY_SP, name);
        let source = string(ast, "styled-components");
        if ast.is_module() {
            let spec = ast.import_default_specifier(DUMMY_SP, local);
            let specs =
                ast.add_sub_range([ImportDeclarationSpecifier::ImportDefaultSpecifier(spec)]);
            output.push(ast.stmt_import_declaration(
                DUMMY_SP,
                specs,
                source,
                SubRange::empty(),
                None,
                ImportOrExportKind::Value,
            ));
        } else {
            let require = ident(ast, "require");
            let init = call(ast, require, Expr::StringLiteral(source));
            let init = member(ast, init, "default");
            output.push(variable(ast, local, Some(init)));
        }
    }
    for stmt in body {
        output.push(stmt);
        if let Some(v) = top_level_var(ast, stmt) {
            for s in v.declarators(ast).iter() {
                if let BindingPatternData::BindingIdentifier(i) =
                    ast.binding_pattern_data(ast.get_node_in_sub_range(s).id(ast))
                    && let Some(stmts) = pass.after.remove(ast.get_utf8(i.name(ast)))
                {
                    output.extend(stmts.into_iter().rev());
                }
            }
        }
    }
    output.extend(pass.after.into_values().flatten());
    output.extend(pass.tail);
    let body = ast.add_sub_range(output);
    program.set_body(ast, body);
}

struct CssProp<'s, 'a> {
    ast: &'s mut Ast<'a>,
    bindings: &'s mut Bindings<'a>,
    semantic: &'s Semantic<'a>,
    scope: ScopeId,
    used: FxHashSet<&'a str>,
    suffixes: FxHashMap<String, u32>,
    import: Option<AstUtf8>,
    after: BTreeMap<&'a str, Vec<Stmt>>,
    tail: Vec<Stmt>,
    before: Vec<Stmt>,
    deferred: bool,
    in_field: bool,
}

fn top_level_var(ast: &Ast, stmt: Stmt) -> Option<VariableDeclaration> {
    match ast.stmt_data(stmt) {
        StmtData::Declaration(d) => d.as_variable_declaration(ast),
        StmtData::ExportNamedDeclaration(e) => e.declaration(ast)?.as_variable_declaration(ast),
        _ => None,
    }
}

impl<'a> CssProp<'_, 'a> {
    fn visit_top_level(&mut self, mut stmt: Stmt, body: &mut Vec<Stmt>) {
        if let Some(mut var) = top_level_var(self.ast, stmt)
            && var.declarators(self.ast).len() > 1
        {
            let mut start = 0;
            for (i, slot) in var.declarators(self.ast).iter().enumerate() {
                let d = self.ast.get_node_in_sub_range(slot);
                d.visit_mut_with(self);
                if self.before.is_empty() {
                    continue;
                }
                // An eager wrapper may depend on an earlier declarator of this
                // very statement. Insert it immediately before its own initializer.
                if i > start {
                    body.push(stmt);
                    (stmt, var) = split_declaration(self.ast, stmt, var, i - start);
                    start = i;
                }
                body.append(&mut self.before);
            }
        } else {
            stmt.visit_mut_with(self);
            body.append(&mut self.before);
        }
        body.push(stmt);
    }

    fn fresh(&mut self, prefix: &str) -> AstUtf8 {
        if self.used.is_empty() {
            for (id, k) in self.ast.node_kinds().iter_enumerated() {
                if matches!(
                    k,
                    NodeKind::BindingIdentifier
                        | NodeKind::IdentifierReference
                        | NodeKind::JsxIdentifier
                ) {
                    let name = match self.ast.kind_data(id) {
                        NodeKindData::BindingIdentifier(i) => i.name(self.ast),
                        NodeKindData::IdentifierReference(i) => i.name(self.ast),
                        NodeKindData::JsxIdentifier(i) => i.name(self.ast),
                        _ => unreachable!(),
                    };
                    self.used.insert(self.ast.get_utf8(name));
                }
            }
        }
        let next = self.suffixes.entry(prefix.to_owned()).or_default();
        loop {
            *next += 1;
            let name = if *next == 1 {
                prefix.into()
            } else {
                format!("{prefix}{next}")
            };
            if !self.used.contains(name.as_str()) {
                let name = self.ast.add_utf8(&name);
                self.used.insert(self.ast.get_utf8(name));
                return name;
            }
        }
    }
    fn factory(&mut self) -> Expr {
        let (name, kind) = if let Some(factory) = self.bindings.factory {
            factory
        } else {
            let name = self.fresh("_styled");
            self.import = Some(name);
            let factory = (self.ast.get_utf8(name), Import::Styled);
            self.bindings.factory = Some(factory);
            factory
        };
        let expr = ident(self.ast, name);
        self.bindings.record_factory(expr, kind);
        if matches!(kind, Import::Namespace | Import::Require) {
            member(self.ast, expr, "default")
        } else {
            expr
        }
    }
    fn forward(&mut self, expr: Expr, attrs: &mut Vec<JsxAttributeItem>) -> Expr {
        let name = self.fresh("$_css");
        let span = expr.span(self.ast);
        let attr_name = self.ast.jsx_identifier(span, name);
        let value = self
            .ast
            .jsx_expression_container(span, JsxExpression::Expr(expr));
        let attr = self.ast.jsx_attribute(
            span,
            JsxAttributeName::JsxIdentifier(attr_name),
            Some(JsxAttributeValue::JsxExpressionContainer(value)),
        );
        attrs.push(JsxAttributeItem::JsxAttribute(attr));
        let p = ident(self.ast, "p");
        member(self.ast, p, self.ast.get_utf8(name))
    }
    fn object(&mut self, obj: ObjectExpression, attrs: &mut Vec<JsxAttributeItem>) {
        for slot in obj.properties(self.ast).iter() {
            match self
                .ast
                .object_property_kind_data(self.ast.get_node_in_sub_range(slot))
            {
                ObjectPropertyKindData::SpreadElement(s) => {
                    let e = s.argument(self.ast);
                    if let ExprData::ObjectExpression(o) = self.ast.expr_data(e) {
                        self.object(o, attrs);
                    } else {
                        let e = self.forward(e, attrs);
                        s.set_argument(self.ast, e);
                    }
                }
                ObjectPropertyKindData::ObjectProperty(p) => {
                    if p.computed(self.ast)
                        && let PropertyKeyData::Expr(e) =
                            self.ast.property_key_data(p.key(self.ast))
                        && !is_literal(self.ast, e)
                    {
                        let e = self.forward(e, attrs);
                        p.set_key(self.ast, PropertyKey::Expr(e));
                    }
                    let e = p.value(self.ast);
                    if let ExprData::ObjectExpression(o) = self.ast.expr_data(e) {
                        self.object(o, attrs);
                    } else if !is_literal(self.ast, e)
                        && !p.method(self.ast)
                        && p.kind(self.ast) == PropertyKind::Init
                    {
                        let e = self.forward(e, attrs);
                        p.set_value(self.ast, e);
                        p.set_shorthand(self.ast, false);
                    }
                }
            }
        }
    }
    fn css_tag(&self, expr: Expr) -> bool {
        if self.bindings.import(self.ast, expr) == Some(Import::Css) {
            return true;
        }
        // The css prop also accepts the unimported `css` macro spelling.
        let ExprData::IdentifierReference(id) = self.ast.expr_data(expr) else {
            return false;
        };
        self.ast.get_utf8(id.name(self.ast)) == "css"
            && self
                .semantic
                .reference_of(id.node_id())
                .is_some_and(|r| self.semantic.reference(r).symbol.is_none())
    }

    fn styles(
        &mut self,
        value: JsxAttributeValue,
        attrs: &mut Vec<JsxAttributeItem>,
        factory: Expr,
    ) -> Option<Expr> {
        let tpl = match self.ast.jsx_attribute_value_data(value) {
            JsxAttributeValueData::StringLiteral(s) => {
                let text = self.ast.get_wtf8(s.value(self.ast)).to_string_lossy();
                let escaped = text
                    .replace('\\', "\\\\")
                    .replace('`', "\\`")
                    .replace("${", "\\${");
                let raw = self.ast.add_utf8(&escaped);
                let q = self.ast.template_element(
                    s.span(self.ast),
                    s.value(self.ast),
                    raw,
                    true,
                    false,
                );
                let qs = self.ast.add_sub_range([q]);
                self.ast
                    .template_literal(s.span(self.ast), qs, SubRange::empty())
            }
            JsxAttributeValueData::JsxExpressionContainer(c) => {
                let JsxExpressionData::Expr(e) =
                    self.ast.jsx_expression_data(c.expression(self.ast))
                else {
                    return None;
                };
                match self.ast.expr_data(e) {
                    ExprData::ObjectExpression(o) => {
                        let start = attrs.len();
                        self.object(o, attrs);
                        let style = if attrs.len() == start {
                            e
                        } else {
                            arrow(self.ast, e)
                        };
                        return Some(call(self.ast, factory, style));
                    }
                    ExprData::TemplateLiteral(t) => t,
                    ExprData::TaggedTemplateExpression(t) if self.css_tag(t.tag(self.ast)) => {
                        t.quasi(self.ast)
                    }
                    _ => {
                        let q = |ast: &mut Ast, tail| {
                            ast.template_element(
                                DUMMY_SP,
                                ast.empty_wtf8(),
                                ast.empty_utf8(),
                                tail,
                                false,
                            )
                        };
                        let qs = [q(self.ast, false), q(self.ast, true)];
                        let qs = self.ast.add_sub_range(qs);
                        let es = self.ast.add_sub_range([e]);
                        self.ast.template_literal(DUMMY_SP, qs, es)
                    }
                }
            }
            _ => return None,
        };
        let expressions = tpl.expressions(self.ast);
        for slot in expressions.iter() {
            let e = self.ast.get_node_in_sub_range(slot);
            if !is_literal(self.ast, e)
                && !matches!(
                    self.ast.expr_data(e),
                    ExprData::Function(_) | ExprData::ArrowFunctionExpression(_)
                )
            {
                let read = self.forward(e, attrs);
                let getter = arrow(self.ast, read);
                expressions.replace_slot(self.ast, slot, getter);
            }
        }
        Some(
            self.ast
                .expr_tagged_template_expression(DUMMY_SP, factory, None, tpl),
        )
    }

    fn element(&mut self, el: JsxElement) -> Option<Expr> {
        el.visit_mut_children_with(self);
        let opening = el.opening_element(self.ast);
        let attrs = opening.attributes(self.ast);
        let (index, value) = attrs.iter().enumerate().find_map(|(i, s)| {
            let JsxAttributeItemData::JsxAttribute(a) = self
                .ast
                .jsx_attribute_item_data(self.ast.get_node_in_sub_range(s))
            else {
                return None;
            };
            let JsxAttributeNameData::JsxIdentifier(n) =
                self.ast.jsx_attribute_name_data(a.name(self.ast))
            else {
                return None;
            };
            (self.ast.get_utf8(n.name(self.ast)) == "css")
                .then(|| a.value(self.ast).map(|v| (i, v)))
                .flatten()
        })?;
        let tag = opening.name(self.ast);
        let mut path = Vec::new();
        match self.ast.jsx_element_name_data(tag) {
            JsxElementNameData::JsxIdentifier(i) => path.push(i),
            JsxElementNameData::JsxMemberExpression(mut m) => loop {
                path.push(m.property(self.ast));
                match self
                    .ast
                    .jsx_member_expression_object_data(m.object(self.ast))
                {
                    JsxMemberExpressionObjectData::JsxIdentifier(i) => {
                        path.push(i);
                        path.reverse();
                        break;
                    }
                    JsxMemberExpressionObjectData::JsxMemberExpression(next) => m = next,
                }
            },
            JsxElementNameData::JsxNamespacedName(_) => return None,
        }
        let root = self.ast.get_utf8(path[0].name(self.ast));
        let intrinsic = path.len() == 1
            && (root.starts_with(|c: char| c.is_ascii_lowercase()) || root.contains('-'));
        let mut target = if intrinsic {
            Expr::StringLiteral(string(self.ast, root))
        } else {
            ident(self.ast, root)
        };
        for i in &path[1..] {
            target = member(self.ast, target, self.ast.get_utf8(i.name(self.ast)));
        }
        let factory = self.factory();
        let styled = call(self.ast, factory, target);
        let mut next = Vec::new();
        next.extend(
            attrs
                .iter()
                .take(index)
                .map(|s| self.ast.get_node_in_sub_range(s)),
        );
        let init = self.styles(value, &mut next, styled)?;
        next.extend(
            attrs
                .iter()
                .skip(index + 1)
                .map(|s| self.ast.get_node_in_sub_range(s)),
        );
        let attrs = self.ast.add_sub_range(next);
        opening.set_attributes(self.ast, attrs);
        let base = path
            .iter()
            .map(|i| self.ast.get_utf8(i.name(self.ast)))
            .collect::<Vec<_>>()
            .join("_")
            .to_case(Case::Pascal);
        let id = self.fresh(&format!(
            "_Styled{}",
            base.trim_end_matches(char::is_numeric)
        ));
        let name = self.ast.jsx_identifier(tag.span(self.ast), id);
        opening.set_name(self.ast, JsxElementName::JsxIdentifier(name));
        if let Some(c) = el.closing_element(self.ast) {
            let name = self.ast.jsx_identifier(c.name(self.ast).span(self.ast), id);
            c.set_name(self.ast, JsxElementName::JsxIdentifier(name));
        }
        let anchor = (!intrinsic && path.len() == 1).then_some(root);
        if self.in_field {
            return Some(self.lazy_field_element(el, id, init, anchor));
        }
        let local = self.ast.binding_identifier(DUMMY_SP, id);
        let stmt = variable(self.ast, local, Some(init));
        if self.deferred {
            self.schedule_deferred(stmt, anchor);
        } else {
            self.before.push(stmt);
        }
        None
    }

    fn schedule_deferred(&mut self, stmt: Stmt, anchor: Option<&'a str>) {
        if let Some(root) = anchor
            && self.semantic.binding(self.scope, root.as_bytes()).is_some()
        {
            self.after.entry(root).or_default().push(stmt);
        } else {
            self.tail.push(stmt);
        }
    }

    /// Field initializers run on construction. Even a declared root does not
    /// imply that its members are ready. Initialize once at the JSX read site;
    /// both the cache variable and its initializer function are module-hoisted.
    fn lazy_field_element(
        &mut self,
        el: JsxElement,
        name: AstUtf8,
        init: Expr,
        anchor: Option<&'a str>,
    ) -> Expr {
        let init_name = self.fresh("_initStyled");
        let ast = &mut *self.ast;
        let local = ast.binding_identifier(DUMMY_SP, name);
        self.tail.push(variable(ast, local, None));

        let target =
            ast.assignment_target_simple_assignment_target_identifier_reference(DUMMY_SP, name);
        let assign =
            ast.expr_assignment_expression(DUMMY_SP, target, init, AssignmentOperator::Assign);
        let stmt = ast.stmt_expression_statement(DUMMY_SP, assign);
        let statements = ast.add_sub_range([stmt]);
        let body = ast.function_body(DUMMY_SP, SubRange::empty(), statements);
        let id = ast.binding_identifier(DUMMY_SP, init_name);
        let params = ast.formal_parameters(
            DUMMY_SP,
            SubRange::empty(),
            None,
            FormalParameterKind::FormalParameters,
        );
        let initializer = ast.stmt_decl_function(
            DUMMY_SP,
            FunctionType::FunctionDeclaration,
            Some(id),
            None,
            None,
            params,
            None,
            body,
            false,
            false,
        );

        let cached = ast.expr_identifier_reference(DUMMY_SP, name);
        let callee = ast.expr_identifier_reference(DUMMY_SP, init_name);
        let call =
            ast.expr_call_expression(DUMMY_SP, callee, None, SubRange::empty(), false, false);
        let ensure = ast.expr_logical_expression(DUMMY_SP, cached, call, LogicalOperator::Or);
        let expressions = ast.add_sub_range([ensure, Expr::JsxElement(el)]);
        let sequence = ast.expr_sequence_expression(el.span(ast), expressions);
        let result = ast.expr_parenthesized_expression(el.span(ast), sequence);
        // Keep the factory at its usual position for display names and SSR IDs.
        self.schedule_deferred(initializer, anchor);
        result
    }
}

impl<'a> VisitMut<'a> for CssProp<'_, 'a> {
    const VISIT_TS_TYPES: bool = false;
    fn ast(&mut self) -> &mut Ast<'a> {
        self.ast
    }
    fn visit_mut_function(&mut self, f: Function) -> Option<Function> {
        let old = std::mem::replace(&mut self.deferred, true);
        f.visit_mut_children_with(self);
        self.deferred = old;
        None
    }
    fn visit_mut_arrow_function_expression(
        &mut self,
        f: ArrowFunctionExpression,
    ) -> Option<ArrowFunctionExpression> {
        let old = std::mem::replace(&mut self.deferred, true);
        f.visit_mut_children_with(self);
        self.deferred = old;
        None
    }
    fn visit_mut_property_definition(
        &mut self,
        field: PropertyDefinition,
    ) -> Option<PropertyDefinition> {
        if self.in_field || field.r#static(self.ast) {
            return field.visit_mut_children_with(self);
        }
        // Decorators and computed keys run at class definition, not construction.
        field.decorators(self.ast).visit_mut_with(self);
        field.key(self.ast).visit_mut_with(self);
        self.in_field = true;
        if let Some(value) = field.value(self.ast).visit_mut_with(self) {
            field.set_value(self.ast, value);
        }
        self.in_field = false;
        None
    }
    fn visit_mut_expr(&mut self, expr: Expr) -> Option<Expr> {
        if let Some(el) = expr.as_jsx_element(self.ast) {
            self.element(el)
        } else {
            expr.visit_mut_children_with(self)
        }
    }

    fn visit_mut_jsx_child(&mut self, child: JsxChild) -> Option<JsxChild> {
        if let Some(el) = child.as_jsx_element(self.ast) {
            let expr = self.element(el)?;
            Some(
                self.ast.jsx_child_jsx_expression_container(
                    el.span(self.ast),
                    JsxExpression::Expr(expr),
                ),
            )
        } else {
            child.visit_mut_children_with(self)
        }
    }

    fn visit_mut_jsx_attribute_value(
        &mut self,
        value: JsxAttributeValue,
    ) -> Option<JsxAttributeValue> {
        if let Some(el) = value.as_jsx_element(self.ast) {
            let expr = self.element(el)?;
            Some(self.ast.jsx_attribute_value_jsx_expression_container(
                el.span(self.ast),
                JsxExpression::Expr(expr),
            ))
        } else {
            value.visit_mut_children_with(self)
        }
    }
}

/// Keep the prefix in the original statement and return a matching declaration
/// for the suffix. Both keep their export status; the wrapper between them does not.
fn split_declaration(
    ast: &mut Ast,
    stmt: Stmt,
    var: VariableDeclaration,
    at: usize,
) -> (Stmt, VariableDeclaration) {
    let mut prefix = var.declarators(ast);
    let suffix = prefix.split_off(at);
    let end = ast
        .get_node_in_sub_range(prefix.last().unwrap())
        .span(ast)
        .end;
    let start = ast
        .get_node_in_sub_range(suffix.first().unwrap())
        .span(ast)
        .start;
    let span = var.span(ast);
    var.set_declarators(ast, prefix);
    var.set_span(ast, Span::new(span.start, end));
    let span = Span::new(start, span.end);
    let next = ast.variable_declaration(span, var.kind(ast), suffix, var.declare(ast));
    let decl = Decl::VariableDeclaration(next);
    let stmt = if let StmtData::ExportNamedDeclaration(export) = ast.stmt_data(stmt) {
        export.set_span(ast, Span::new(export.span(ast).start, end));
        ast.stmt_export_named_declaration(
            span,
            Some(decl),
            SubRange::empty(),
            None,
            SubRange::empty(),
            export.export_kind(ast),
        )
    } else {
        Stmt::Declaration(decl)
    };
    (stmt, next)
}

fn is_literal(ast: &Ast, e: Expr) -> bool {
    matches!(
        ast.expr_data(e),
        ExprData::StringLiteral(_)
            | ExprData::NumericLiteral(_)
            | ExprData::BigIntLiteral(_)
            | ExprData::BooleanLiteral(_)
            | ExprData::NullLiteral(_)
            | ExprData::RegExpLiteral(_)
    )
}
fn ident(ast: &mut Ast, name: &str) -> Expr {
    let name = ast.add_utf8(name);
    ast.expr_identifier_reference(DUMMY_SP, name)
}
fn variable(ast: &mut Ast, local: BindingIdentifier, init: Option<Expr>) -> Stmt {
    let d = ast.variable_declarator(
        DUMMY_SP,
        BindingPattern::BindingIdentifier(local),
        None,
        init,
        false,
    );
    let ds = ast.add_sub_range([d]);
    Stmt::Declaration(Decl::VariableDeclaration(ast.variable_declaration(
        DUMMY_SP,
        VariableKind::Var,
        ds,
        false,
    )))
}
fn arrow(ast: &mut Ast, value: Expr) -> Expr {
    let p = ast.add_utf8("p");
    let p = ast.binding_identifier(DUMMY_SP, p);
    let param = ast.formal_parameter(
        DUMMY_SP,
        SubRange::empty(),
        FormalParameterPattern::BindingIdentifier(p),
        None,
        None,
        false,
    );
    let items = ast.add_sub_range([FormalParameterItem::FormalParameter(param)]);
    let params = ast.formal_parameters(
        DUMMY_SP,
        items,
        None,
        FormalParameterKind::ArrowFormalParameters,
    );
    ast.expr_arrow_function_expression(
        DUMMY_SP,
        true,
        false,
        None,
        params,
        None,
        ArrowFunctionBody::Expr(value),
    )
}
