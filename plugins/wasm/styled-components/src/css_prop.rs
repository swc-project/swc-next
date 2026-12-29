use std::collections::BTreeMap;

use convert_case::{Case, Casing};
use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_ecma_ast::*;
use swc_next_ecma_semantic::Semantic;

use crate::{
    bindings::{Bindings, Import},
    template,
    transform::{call, member, string},
};

pub fn process<'a>(
    ast: &mut Ast<'a>,
    bindings: &mut Bindings<'a>,
    semantic: &Semantic<'a>,
    minify: bool,
) {
    let program = ast.root_program();
    let mut declarations = TopLevelBindingCollector {
        ast,
        semantic,
        bindings: FxHashSet::default(),
    };
    program.visit_with(&mut declarations);
    let top_level = declarations.bindings;
    let mut pass = CssProp {
        ast,
        bindings,
        semantic,
        minify,
        top_level,
        used: FxHashSet::default(),
        suffixes: FxHashMap::default(),
        import: None,
        after: BTreeMap::new(),
        tail: Vec::new(),
    };
    program.visit_mut_with(&mut pass);
    if pass.after.is_empty() && pass.tail.is_empty() {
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
            output.push(variable(ast, local, init));
        }
    }
    // CommonJS factories, unlike imports, are initialized in statement order.
    let mut pending_factory = match pass.bindings.factory {
        Some((_, Import::Require(local))) => Some(local),
        _ => None,
    };
    let mut deferred = Vec::new();
    // Only standalone var/let/const statements are SWC Decl::Var anchors.
    // Exported declarations and using declarations do not consume a group.
    for slot in program.body(ast).iter() {
        let stmt = ast.get_node_in_sub_range(slot);
        output.push(stmt);
        let (decl, standalone) = match ast.stmt_data(stmt) {
            StmtData::Declaration(decl) => (Some(decl), true),
            StmtData::ExportNamedDeclaration(export) if pending_factory.is_some() => {
                (export.declaration(ast), false)
            }
            _ => continue,
        };
        if let Some(v) = decl.and_then(|d| d.as_variable_declaration(ast)) {
            let anchor = standalone
                && matches!(
                    v.kind(ast),
                    VariableKind::Var | VariableKind::Let | VariableKind::Const
                );
            for s in v.declarators(ast).iter() {
                let BindingPatternData::BindingIdentifier(i) =
                    ast.binding_pattern_data(ast.get_node_in_sub_range(s).id(ast))
                else {
                    continue;
                };
                if pending_factory == Some(i) {
                    pending_factory = None;
                    output.append(&mut deferred);
                }
                if anchor
                    && let Some(symbol) = semantic.symbol_of(i.node_id())
                    && let Some(stmts) = pass.after.remove(&(ast.get_utf8(i.name(ast)), symbol))
                {
                    let dest = if pending_factory.is_some() {
                        &mut deferred
                    } else {
                        &mut output
                    };
                    dest.extend(stmts.into_iter().rev());
                }
            }
        }
    }
    output.extend(deferred);
    output.extend(pass.after.into_values().flatten());
    output.extend(pass.tail);
    let body = ast.add_sub_range(output);
    program.set_body(ast, body);
}

// Match upstream's binding collector: walk statements (including blocks), but
// not function bodies or variable initializers. A scope lookup alone differs.
struct TopLevelBindingCollector<'s, 'a> {
    ast: &'s Ast<'a>,
    semantic: &'s Semantic<'a>,
    bindings: FxHashSet<SymbolId>,
}

impl TopLevelBindingCollector<'_, '_> {
    fn add(&mut self, id: BindingIdentifier) {
        if let Some(symbol) = self.semantic.symbol_of(id.node_id()) {
            self.bindings.insert(symbol);
        }
    }

    fn pattern(&mut self, pattern: BindingPattern) {
        let ast = self.ast;
        match ast.binding_pattern_data(pattern) {
            BindingPatternData::BindingIdentifier(id) => self.add(id),
            BindingPatternData::AssignmentPattern(p) => self.pattern(p.left(ast)),
            BindingPatternData::ArrayPattern(p) => {
                for slot in p.elements(ast).iter() {
                    if let Some(element) = ast.get_node_in_sub_range(slot) {
                        self.pattern(element);
                    }
                }
            }
            BindingPatternData::ObjectPattern(p) => {
                for slot in p.properties(ast).iter() {
                    self.pattern(ast.get_node_in_sub_range(slot).value(ast));
                }
            }
            _ => {}
        }
    }
}

impl<'a> Visit<'a> for TopLevelBindingCollector<'_, 'a> {
    const VISIT_TS_TYPES: bool = false;
    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn visit_decl(&mut self, decl: Decl) {
        let id = match self.ast.decl_data(decl) {
            DeclData::Class(c) => c.id(self.ast),
            DeclData::Function(f) => f.id(self.ast),
            _ => return decl.visit_children_with(self),
        };
        if let Some(id) = id {
            self.add(id);
        }
    }

    fn visit_variable_declarator(&mut self, var: VariableDeclarator) {
        self.pattern(var.id(self.ast));
    }

    fn visit_import_declaration_specifier(&mut self, spec: ImportDeclarationSpecifier) {
        let id = match self.ast.import_declaration_specifier_data(spec) {
            ImportDeclarationSpecifierData::ImportSpecifier(s) => s.local(self.ast),
            ImportDeclarationSpecifierData::ImportDefaultSpecifier(s) => s.local(self.ast),
            ImportDeclarationSpecifierData::ImportNamespaceSpecifier(s) => s.local(self.ast),
        };
        self.add(id);
    }

    fn visit_arrow_function_expression(&mut self, _: ArrowFunctionExpression) {}
    fn visit_function(&mut self, _: Function) {}
    fn visit_binding_pattern(&mut self, _: BindingPattern) {}
}

struct CssProp<'s, 'a> {
    ast: &'s mut Ast<'a>,
    bindings: &'s mut Bindings<'a>,
    semantic: &'s Semantic<'a>,
    minify: bool,
    top_level: FxHashSet<SymbolId>,
    used: FxHashSet<&'a str>,
    suffixes: FxHashMap<String, u32>,
    import: Option<AstUtf8>,
    after: BTreeMap<(&'a str, SymbolId), Vec<Stmt>>,
    tail: Vec<Stmt>,
}

impl<'a> CssProp<'_, 'a> {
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
        if matches!(kind, Import::Namespace | Import::Require(_)) {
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
    fn object(&mut self, obj: ObjectExpression, attrs: &mut Vec<JsxAttributeItem>) -> Expr {
        // Enumerate spreads and coerce computed keys at the JSX site. Methods
        // and accessors also need the scope in which they were defined.
        let properties = obj.properties(self.ast);
        for slot in properties.iter() {
            let prop = self.ast.get_node_in_sub_range(slot);
            if prop.as_object_property(self.ast).is_none_or(|p| {
                p.computed(self.ast) || p.method(self.ast) || p.kind(self.ast) != PropertyKind::Init
            }) {
                return self.forward(Expr::ObjectExpression(obj), attrs);
            }
        }
        for slot in properties.iter() {
            let prop = self.ast.get_node_in_sub_range(slot);
            let p = prop.as_object_property(self.ast).unwrap();
            let e = p.value(self.ast);
            if let ExprData::ObjectExpression(o) = self.ast.expr_data(e) {
                let value = self.object(o, attrs);
                p.set_value(self.ast, value);
            } else if !is_literal(self.ast, e) {
                let e = self.forward(e, attrs);
                p.set_value(self.ast, e);
                p.set_shorthand(self.ast, false);
            }
        }
        Expr::ObjectExpression(obj)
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
                        let e = self.object(o, attrs);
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
        // Remove commented interpolations before turning them into JSX props.
        if self.minify {
            template::minify(self.ast, tpl);
        }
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
}

impl<'a> VisitMut<'a> for CssProp<'_, 'a> {
    const VISIT_TS_TYPES: bool = false;
    fn ast(&mut self) -> &mut Ast<'a> {
        self.ast
    }

    fn visit_mut_jsx_element(&mut self, el: JsxElement) -> Option<JsxElement> {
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
        self.bindings.record_css_prop(styled);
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
        let local = self.ast.binding_identifier(DUMMY_SP, id);
        let stmt = variable(self.ast, local, init);
        if path.len() == 1
            && !intrinsic
            && let Some(symbol) = self
                .semantic
                .reference_of(path[0].node_id())
                .and_then(|r| self.semantic.reference(r).symbol)
            && self.top_level.contains(&symbol)
        {
            self.after.entry((root, symbol)).or_default().push(stmt);
        } else {
            self.tail.push(stmt);
        }
        None
    }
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
fn variable(ast: &mut Ast, local: BindingIdentifier, init: Expr) -> Stmt {
    let d = ast.variable_declarator(
        DUMMY_SP,
        BindingPattern::BindingIdentifier(local),
        None,
        Some(init),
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
