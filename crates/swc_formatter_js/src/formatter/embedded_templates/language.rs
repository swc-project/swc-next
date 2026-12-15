//! Template languages selected by JS tags, magic comments, or enclosing syntax.

use std::collections::{HashMap, HashSet};

use swc_next_ecma_ast::{
    ArgumentData, Ast, CallExpression, Comment, Expr, ExprData, GetSpan, JsxAttribute,
    JsxAttributeItemData, JsxAttributeNameData, JsxAttributeValueData, JsxChildData, JsxElement,
    JsxElementNameData, JsxExpressionContainer, JsxExpressionData, MemberExpression, NodeId,
    NodeKind, NodeKindData, ObjectExpression, ObjectPropertyKindData, PropertyKeyData, Span, Stmt,
    TemplateLiteral, TsTypeData, TsTypeNameData, Visit, VisitWith,
};

use crate::formatter::{Formatter, source::is_source_whitespace};

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
#[repr(u8)]
pub(in crate::formatter) enum TemplateLanguage {
    Css,
    Graphql,
    Html,
    Angular,
    Markdown,
}

impl TemplateLanguage {
    pub(in crate::formatter) fn from_comment(raw: &str) -> Option<Self> {
        match raw {
            "/* HTML */" => Some(Self::Html),
            "/* GraphQL */" => Some(Self::Graphql),
            _ => None,
        }
    }

    pub(super) fn name(self) -> &'static str {
        match self {
            Self::Css => "css",
            Self::Graphql => "graphql",
            Self::Html => "html",
            Self::Angular => "angular",
            Self::Markdown => "markdown",
        }
    }

    pub(super) fn uses_cooked(self) -> bool {
        self != Self::Css
    }
}

impl<'a> Formatter<'a, '_> {
    fn is_css_tag(&self, tag: Expr) -> bool {
        let ast = self.ast;
        let styled = |expr| match self.expression_data(expr) {
            ExprData::MemberExpression(member) => {
                let object = identifier(ast, member.object(ast));
                object == Some("styled")
                    || object.is_some_and(|name| name.starts_with(|c: char| c.is_ascii_uppercase()))
                        && member_identifier(ast, member) == Some("extend")
            }
            ExprData::CallExpression(call) => identifier(ast, call.callee(ast)) == Some("styled"),
            _ => false,
        };
        if styled(tag) {
            return true;
        }
        match self.expression_data(tag) {
            ExprData::IdentifierReference(id) => ast.get_utf8(id.name(ast)) == "css",
            ExprData::MemberExpression(member) => {
                !member.computed(ast)
                    && !member.optional(ast)
                    && identifier(ast, member.object(ast)) == Some("css")
                    && matches!(member_identifier(ast, member), Some("global" | "resolve"))
            }
            ExprData::CallExpression(call) => {
                matches!(self.expression_data(call.callee(ast)), ExprData::MemberExpression(member) if styled(member.object(ast)))
            }
            _ => false,
        }
    }

    pub(in crate::formatter) fn tagged_template_language(
        &self,
        tag: Expr,
        template: TemplateLiteral,
    ) -> Option<TemplateLanguage> {
        let ast = self.ast;
        let tag = unparenthesized(ast, tag);
        if self.is_css_tag(tag) {
            return Some(TemplateLanguage::Css);
        }
        let tag = ast.expr_data(tag);
        let name = match tag {
            ExprData::IdentifierReference(id) => ast.get_utf8(id.name(ast)),
            ExprData::MemberExpression(member)
                if identifier(ast, member.object(ast)) == Some("graphql")
                    && member_identifier(ast, member) == Some("experimental") =>
            {
                "graphql"
            }
            _ => "",
        };
        let tagged = match name {
            "graphql" | "gql" => return Some(TemplateLanguage::Graphql),
            "html" => Some(TemplateLanguage::Html),
            "md" | "markdown" if template.expressions(ast).is_empty() => {
                Some(TemplateLanguage::Markdown)
            }
            _ => None,
        };
        let comment = if ast.comments().is_empty() {
            None
        } else {
            self.plain_template_language(template, None)
        };
        tagged.into_iter().chain(comment).min()
    }

    pub(in crate::formatter) fn plain_template_language(
        &self,
        template: TemplateLiteral,
        direct_call: Option<CallExpression>,
    ) -> Option<TemplateLanguage> {
        let templates = self.embedded_templates.as_deref()?;
        // A sole argument can be queried by the chain printer before its list is entered.
        if let Some(call) = direct_call.or(templates.pending_call.get()) {
            if templates.pending_call.get() == Some(call) {
                templates.pending_call.set(None);
            }
            templates.mark_call_templates(self.ast, call);
        }
        let start = template.span(self.ast).start;
        let syntax = templates.contextual.borrow().get(&start).copied();
        let comment = self
            .annotated_templates
            .binary_search_by_key(&start, |&(pos, _)| pos)
            .ok()
            .map(|index| self.annotated_templates[index].1);
        syntax.into_iter().chain(comment).min()
    }

    pub(in crate::formatter) fn embedded_operand(
        &self,
        expr: Expr,
        direct_call: Option<CallExpression>,
    ) -> Option<TemplateLiteral> {
        let ast = self.ast;
        match self.uncommented_operand_data(expr)? {
            ExprData::TemplateLiteral(t) => self.plain_template_language(t, direct_call).map(|_| t),
            ExprData::TaggedTemplateExpression(t) => self
                .tagged_template_language(t.tag(ast), t.quasi(ast))
                .map(|_| t.quasi(ast)),
            _ => None,
        }
    }

    pub(in crate::formatter) fn can_embed_template(
        &self,
        template: TemplateLiteral,
        language: TemplateLanguage,
    ) -> bool {
        let ast = self.ast;
        let span = template.span(ast);
        !self.diagnostic_range_is_sensitive(span)
            && !self.lint_line_intersects(span)
            && self.coverage_lines.ranges(span).is_empty()
            && template.quasis(ast).iter().all(|id| {
                let q = ast.get_node_in_sub_range(id);
                !q.is_cooked_undefined(ast)
                    && (!language.uses_cooked() || ast.get_wtf8(q.cooked(ast)).as_str().is_some())
            })
    }
}

impl super::EmbeddedTemplates<'_> {
    // Each owner contributes only its direct template operands. This also covers
    // parentheses removed by the printer and speculative argument layouts.
    fn mark_template(&self, ast: &Ast<'_>, expr: Expr, language: TemplateLanguage) {
        if let Some(template) = unparenthesized(ast, expr).as_template_literal(ast) {
            let mut contextual = self.contextual.borrow_mut();
            let entry = contextual
                .entry(template.span(ast).start)
                .or_insert(language);
            *entry = (*entry).min(language);
        }
    }

    // A template has been reached inside this list. Only direct template operands
    // can give the callee a role, even if another argument contains a nested template.
    fn mark_call_templates(&self, ast: &Ast<'_>, call: CallExpression) {
        let mut literals = call
            .arguments(ast)
            .iter()
            .filter_map(|id| {
                let argument = ast.get_node_in_sub_range(id);
                let ArgumentData::Expr(expr) = ast.argument_data(argument) else {
                    return None;
                };
                unparenthesized(ast, expr).as_template_literal(ast)
            })
            .peekable();
        if literals.peek().is_some() && identifier(ast, call.callee(ast)) == Some("graphql") {
            let mut contextual = self.contextual.borrow_mut();
            for template in literals {
                let language = contextual
                    .entry(template.span(ast).start)
                    .or_insert(TemplateLanguage::Graphql);
                *language = (*language).min(TemplateLanguage::Graphql);
            }
        }
    }

    pub(in crate::formatter) fn mark_jsx_attribute(&self, ast: &Ast<'_>, attr: JsxAttribute) {
        if jsx_name(ast, attr) == Some("css")
            && let Some(value) = attr.value(ast)
            && let JsxAttributeValueData::JsxExpressionContainer(container) =
                ast.jsx_attribute_value_data(value)
            && let Some(expr) = jsx_expression(ast, container)
        {
            self.mark_template(ast, expr, TemplateLanguage::Css);
        }
    }

    pub(in crate::formatter) fn mark_jsx_children(&self, ast: &Ast<'_>, element: JsxElement) {
        if is_styled_jsx(ast, element) {
            for id in element.children(ast).iter() {
                if let JsxChildData::JsxExpressionContainer(container) =
                    ast.jsx_child_data(ast.get_node_in_sub_range(id))
                    && let Some(expr) = jsx_expression(ast, container)
                {
                    self.mark_template(ast, expr, TemplateLanguage::Css);
                }
            }
        }
    }

    pub(in crate::formatter) fn mark_component_properties(
        &self,
        ast: &Ast<'_>,
        call: CallExpression,
    ) {
        if identifier(ast, call.callee(ast)) == Some("Component") {
            for id in call.arguments(ast).iter() {
                if let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id))
                    && let ExprData::ObjectExpression(object) = ast.expr_data(arg)
                {
                    angular_properties(ast, object, &mut |expr, language| {
                        self.mark_template(ast, expr, language)
                    });
                }
            }
        }
    }
}

fn unparenthesized(ast: &Ast<'_>, mut expr: Expr) -> Expr {
    while let ExprData::ParenthesizedExpression(pair) = ast.expr_data(expr) {
        expr = pair.expression(ast);
    }
    expr
}

fn identifier<'a>(ast: &Ast<'a>, expr: Expr) -> Option<&'a str> {
    match ast.expr_data(unparenthesized(ast, expr)) {
        ExprData::IdentifierReference(id) => Some(ast.get_utf8(id.name(ast))),
        _ => None,
    }
}

fn member_identifier<'a>(ast: &Ast<'a>, member: MemberExpression) -> Option<&'a str> {
    match ast.property_key_data(member.property(ast)) {
        PropertyKeyData::IdentifierName(id) => Some(ast.get_utf8(id.name(ast))),
        PropertyKeyData::Expr(expr) => identifier(ast, expr),
    }
}

fn jsx_name<'a>(ast: &Ast<'a>, attr: JsxAttribute) -> Option<&'a str> {
    match ast.jsx_attribute_name_data(attr.name(ast)) {
        JsxAttributeNameData::JsxIdentifier(id) => Some(ast.get_utf8(id.name(ast))),
        _ => None,
    }
}

fn jsx_expression(ast: &Ast<'_>, container: JsxExpressionContainer) -> Option<Expr> {
    match ast.jsx_expression_data(container.expression(ast)) {
        JsxExpressionData::Expr(expr) => Some(expr),
        _ => None,
    }
}

fn is_styled_jsx(ast: &Ast<'_>, element: JsxElement) -> bool {
    let opening = element.opening_element(ast);
    let JsxElementNameData::JsxIdentifier(tag) = ast.jsx_element_name_data(opening.name(ast))
    else {
        return false;
    };
    ast.get_utf8(tag.name(ast)) == "style"
        && opening.attributes(ast).iter().any(|id| {
            match ast.jsx_attribute_item_data(ast.get_node_in_sub_range(id)) {
                JsxAttributeItemData::JsxAttribute(attr) => jsx_name(ast, attr) == Some("jsx"),
                _ => false,
            }
        })
}

struct LanguageComment {
    language: TemplateLanguage,
    owner: Option<NodeId>,
    preceding: Option<u32>,
}

// A leading marker belongs to the outer expression starting at the next token.
// For example, a marker on a member access does not annotate its receiver.
fn language_comments(
    ast: &Ast<'_>,
    markers: &[(usize, TemplateLanguage)],
) -> HashMap<u32, LanguageComment> {
    let source = ast.source();
    let mut heads = HashMap::new();
    let comments = ast.comments();
    let adjacent = |left: &Comment, right: &Comment| {
        source[left.span.end as usize..right.span.start as usize]
            .chars()
            .all(is_source_whitespace)
    };
    let mut markers = markers.iter().copied().peekable();
    while let Some((index, mut language)) = markers.next() {
        let mut first = index;
        while first > 0 && adjacent(&comments[first - 1], &comments[first]) {
            first -= 1;
        }
        let mut last = index;
        while last + 1 < comments.len() && adjacent(&comments[last], &comments[last + 1]) {
            last += 1;
        }
        while let Some((_, other)) = markers.next_if(|&(index, _)| index <= last) {
            language = language.min(other);
        }
        let end = comments[last].span.end;
        let next = source[end as usize..].trim_start_matches(is_source_whitespace);
        if !next.starts_with(['(', '`']) {
            continue;
        }
        let start = (source.len() - next.len()) as u32;
        // An end-of-line marker can trail the previous statement or list item.
        // Its owning node ends at the previous token, before any list comma.
        let breaks = ['\n', '\r', '\u{2028}', '\u{2029}'];
        let before = &source[..comments[first].span.start as usize];
        let prefix = before.trim_end_matches(is_source_whitespace);
        let preceding = (source[end as usize..start as usize].contains(breaks)
            && !prefix.is_empty()
            && !before[prefix.len()..].contains(breaks))
        .then(|| {
            prefix
                .strip_suffix(',')
                .unwrap_or(prefix)
                .trim_end_matches(is_source_whitespace)
                .len() as u32
        });
        heads.insert(
            start,
            LanguageComment {
                language,
                owner: None,
                preceding,
            },
        );
    }
    heads
}

fn annotated_template(ast: &Ast<'_>, owner: NodeId) -> Option<TemplateLiteral> {
    let owner = match ast.kind_data(owner) {
        NodeKindData::ExpressionStatement(statement) => {
            return unparenthesized(ast, statement.expression(ast)).as_template_literal(ast);
        }
        NodeKindData::ParenthesizedExpression(pair) => {
            unparenthesized(ast, pair.expression(ast)).node_id()
        }
        _ => owner,
    };
    match ast.kind_data(owner) {
        NodeKindData::TemplateLiteral(template) => Some(template),
        NodeKindData::TsAsExpression(cast) => {
            let TsTypeData::TsTypeReference(ty) = ast.ts_type_data(cast.type_annotation(ast))
            else {
                return None;
            };
            let TsTypeNameData::IdentifierReference(id) = ast.ts_type_name_data(ty.type_name(ast))
            else {
                return None;
            };
            if ast.get_utf8(id.name(ast)) != "const" || ty.type_arguments(ast).is_some() {
                return None;
            }
            unparenthesized(ast, cast.expression(ast)).as_template_literal(ast)
        }
        _ => None,
    }
}

// Follow only statements and expressions containing a marker or its possible
// trailing owner. A worklist avoids recursing down long expression chains.
#[cold]
pub(in crate::formatter) fn annotated_templates(
    ast: &Ast<'_>,
    markers: &[(usize, TemplateLanguage)],
) -> Box<[(u32, TemplateLanguage)]> {
    let mut comments = language_comments(ast, markers);
    if comments.is_empty() {
        return Box::default();
    }
    let mut preceding: HashSet<_> = comments
        .values()
        .filter_map(|head| head.preceding)
        .collect();
    let mut positions: Vec<_> = comments.keys().chain(&preceding).copied().collect();
    positions.sort_unstable();
    let mut search = CommentOwners {
        ast,
        positions,
        comments: &mut comments,
        preceding: &mut preceding,
        pending: Vec::new(),
    };
    ast.root_program().visit_with(&mut search);
    while let Some(node) = search.pending.pop() {
        match node {
            SearchNode::Statement(stmt) => stmt.visit_children_with(&mut search),
            SearchNode::Expression(expr) => expr.visit_children_with(&mut search),
        }
    }
    let mut sites = Vec::new();
    for head in comments.into_values() {
        if head.preceding.is_none_or(|end| preceding.contains(&end))
            && let Some(template) = head.owner.and_then(|id| annotated_template(ast, id))
        {
            sites.push((template.span(ast).start, head.language));
        }
    }
    sites.sort_unstable();
    sites.dedup_by_key(|site| site.0);
    sites.into_boxed_slice()
}

enum SearchNode {
    Statement(Stmt),
    Expression(Expr),
}

struct CommentOwners<'a, 'm> {
    ast: &'a Ast<'a>,
    positions: Vec<u32>,
    comments: &'m mut HashMap<u32, LanguageComment>,
    preceding: &'m mut HashSet<u32>,
    pending: Vec<SearchNode>,
}

impl CommentOwners<'_, '_> {
    fn intersects(&self, span: Span) -> bool {
        let index = self.positions.partition_point(|&pos| pos < span.start);
        self.positions
            .get(index)
            .is_some_and(|&pos| pos <= span.end)
    }
}

impl<'a> Visit<'a> for CommentOwners<'a, '_> {
    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn visit_stmt(&mut self, node: Stmt) {
        if self.intersects(node.span(self.ast)) {
            self.pending.push(SearchNode::Statement(node));
        }
    }

    fn visit_expr(&mut self, node: Expr) {
        if self.intersects(node.span(self.ast)) {
            self.pending.push(SearchNode::Expression(node));
        }
    }

    fn enter_node(&mut self, node: NodeKindData) {
        let id = node.node_id();
        let kind = self.ast.node_kind(id);
        let span = self.ast.span(id);
        if kind.is_expr() || kind.is_stmt() {
            self.preceding.remove(&span.end);
        }
        if (kind.is_expr() || kind == NodeKind::ExpressionStatement)
            && let Some(head) = self.comments.get_mut(&span.start)
            && head.owner.is_none_or(|other| {
                let end = self.ast.span(other).end;
                end < span.end || end == span.end && kind == NodeKind::ExpressionStatement
            })
        {
            head.owner = Some(id);
        }
    }
}

fn angular_properties(
    ast: &Ast<'_>,
    object: ObjectExpression,
    add: &mut impl FnMut(Expr, TemplateLanguage),
) {
    for id in object.properties(ast).iter() {
        let ObjectPropertyKindData::ObjectProperty(p) =
            ast.object_property_kind_data(ast.get_node_in_sub_range(id))
        else {
            continue;
        };
        let PropertyKeyData::IdentifierName(key) = ast.property_key_data(p.key(ast)) else {
            continue;
        };
        if p.computed(ast) {
            continue;
        }
        let value = p.value(ast);
        match ast.get_utf8(key.name(ast)) {
            "template" => add(value, TemplateLanguage::Angular),
            "styles" => {
                if let ExprData::ArrayExpression(array) = ast.expr_data(value) {
                    for id in array.elements(ast).iter() {
                        if let Some(arg) = ast.get_node_in_sub_range(id)
                            && let ArgumentData::Expr(expr) = ast.argument_data(arg)
                        {
                            add(expr, TemplateLanguage::Css);
                        }
                    }
                } else {
                    add(value, TemplateLanguage::Css);
                }
            }
            _ => (),
        }
    }
}
