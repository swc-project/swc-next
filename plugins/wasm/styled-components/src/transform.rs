use std::path::Path;

use siphasher::sip128::SipHasher24;
use swc_next_ecma_ast::*;

use crate::{
    Config,
    bindings::{Bindings, Import, first_arg, key_name},
    template,
};

pub fn process<'a>(ast: &mut Ast<'a>, bindings: &Bindings<'a>, filename: &str, config: &Config) {
    // SourceFile::src_hash in SWC uses SipHash-2-4/128 over the source bytes.
    let hash = config.ssr.then(|| {
        let source = ast.source();
        let hash =
            SipHasher24::new().hash(source.strip_prefix('\u{feff}').unwrap_or(source).as_bytes());
        let folded = hash.h1 ^ hash.h2;
        (folded ^ (folded >> 32)) as u32
    });
    let filename = filename.replace('\\', "/");
    let block = Path::new(&filename)
        .ancestors()
        .filter_map(|p| p.file_stem()?.to_str())
        .find(|s| !config.meaningless_file_names.iter().any(|n| n == s));
    let mut transform = Transform {
        ast,
        bindings,
        config,
        block,
        hash,
        next_id: 0,
        name: None,
    };
    transform.ast.root_program().visit_mut_with(&mut transform);
}

struct Transform<'s, 'a> {
    ast: &'s mut Ast<'a>,
    bindings: &'s Bindings<'a>,
    config: &'s Config,
    block: Option<&'s str>,
    hash: Option<u32>,
    next_id: u32,
    name: Option<&'a str>,
}

impl Transform<'_, '_> {
    fn display_name(&self) -> String {
        let name = self.name.unwrap_or("");
        let mut result = name.to_owned();
        if self.config.file_name
            && let Some(block) = self.block
            && block != name
        {
            result = if block.starts_with(|c: char| c.is_ascii_digit()) {
                format!("sc-{block}")
            } else {
                block.to_owned()
            };
            if !name.is_empty() {
                result.push_str("__");
                result.push_str(name);
            }
        }
        // Match the upstream display-name replacement (/^[a-zA-Z][a-zA-Z0-9]$/).
        if result.len() == 2
            && result.as_bytes()[0].is_ascii_alphabetic()
            && result.as_bytes()[1].is_ascii_alphanumeric()
        {
            result.clear();
        }
        result
    }

    fn configure(&mut self, callee: Expr, tagged: bool) -> Expr {
        let mut existing = None;
        let mut display_name = self.config.display_name;
        let mut hash = self.hash;
        let mut current = callee;
        while let Some((call, member)) = member_call(self.ast, current) {
            if key_name(self.ast, member.property(self.ast)) == Some("withConfig") {
                // Runtime options anywhere in the chain can supply either name.
                let Some(obj) =
                    first_arg(self.ast, call).and_then(|e| e.as_object_expression(self.ast))
                else {
                    return callee;
                };
                for slot in obj.properties(self.ast).iter() {
                    let prop = self.ast.get_node_in_sub_range(slot);
                    match config_key(self.ast, prop) {
                        Some("displayName") => display_name = false,
                        Some("componentId") => hash = None,
                        // A spread or computed key can supply either option.
                        None => return callee,
                        Some(_) => {}
                    }
                }
                if !tagged && existing.is_none() {
                    existing = Some(obj);
                }
            }
            current = member.object(self.ast);
        }

        if !display_name && hash.is_none() {
            return callee;
        }
        let mut props: Vec<_> = existing
            .into_iter()
            .flat_map(|o| {
                o.properties(self.ast)
                    .iter()
                    .map(|s| self.ast.get_node_in_sub_range(s))
            })
            .collect();
        if display_name {
            let name = self.display_name();
            props.push(string_prop(self.ast, "displayName", &name));
        }
        if let Some(hash) = hash {
            let ns = &self.config.namespace;
            let sep = if ns.is_empty() { "" } else { "__" };
            let id = format!("{ns}{sep}sc-{hash:x}-{}", self.next_id);
            self.next_id += 1;
            props.push(string_prop(self.ast, "componentId", &id));
        }
        let props = self.ast.add_sub_range(props);
        if let Some(obj) = existing {
            obj.set_properties(self.ast, props);
            callee
        } else {
            let obj = self.ast.expr_object_expression(DUMMY_SP, props);
            let callee = member(self.ast, callee, "withConfig");
            call(self.ast, callee, obj)
        }
    }
}

impl<'a> VisitMut<'a> for Transform<'_, 'a> {
    const VISIT_TS_TYPES: bool = false;
    fn ast(&mut self) -> &mut Ast<'a> {
        self.ast
    }

    fn visit_mut_variable_declarator(
        &mut self,
        d: VariableDeclarator,
    ) -> Option<VariableDeclarator> {
        let name = match self.ast.binding_pattern_data(d.id(self.ast)) {
            BindingPatternData::BindingIdentifier(i) => Some(self.ast.get_utf8(i.name(self.ast))),
            _ => None,
        };
        let old = std::mem::replace(&mut self.name, name);
        d.visit_mut_children_with(self);
        self.name = old;
        None
    }
    fn visit_mut_assignment_expression(
        &mut self,
        e: AssignmentExpression,
    ) -> Option<AssignmentExpression> {
        let old = self.name;
        if old.is_none()
            && let AssignmentTargetData::SimpleAssignmentTarget(t) =
                self.ast.assignment_target_data(e.left(self.ast))
        {
            self.name = match self.ast.simple_assignment_target_data(t) {
                SimpleAssignmentTargetData::IdentifierReference(i) => {
                    Some(self.ast.get_utf8(i.name(self.ast)))
                }
                SimpleAssignmentTargetData::MemberExpression(m) if !m.computed(self.ast) => {
                    key_name(self.ast, m.property(self.ast))
                }
                _ => None,
            };
        }
        e.visit_mut_children_with(self);
        self.name = old;
        None
    }
    fn visit_mut_object_property(&mut self, p: ObjectProperty) -> Option<ObjectProperty> {
        let old = self.name;
        if !p.method(self.ast) && p.kind(self.ast) == PropertyKind::Init {
            self.name = key_name(self.ast, p.key(self.ast));
        }
        p.visit_mut_children_with(self);
        self.name = old;
        None
    }
    fn visit_mut_property_definition(
        &mut self,
        p: PropertyDefinition,
    ) -> Option<PropertyDefinition> {
        let old = std::mem::replace(&mut self.name, key_name(self.ast, p.key(self.ast)));
        p.visit_mut_children_with(self);
        self.name = old;
        None
    }
    fn visit_mut_expr(&mut self, expr: Expr) -> Option<Expr> {
        let (callee, tagged) = match self.ast.expr_data(expr) {
            ExprData::TaggedTemplateExpression(t) => (t.tag(self.ast), Some(t)),
            ExprData::CallExpression(c) => (c.callee(self.ast), None),
            _ => return expr.visit_mut_children_with(self),
        };
        let helper = self.bindings.import(self.ast, callee);
        let css_prop = helper == Some(Import::CssProp);
        let factory = if css_prop {
            helper
        } else {
            self.bindings.styled_factory(self.ast, callee)
        };
        let recognized = factory.is_some()
            || matches!(
                helper,
                Some(Import::Css | Import::Helper | Import::Effectful)
            );
        if let Some(t) = tagged
            && recognized
            && self.config.minify
            && !css_prop
        {
            template::minify(self.ast, t.quasi(self.ast));
        }
        expr.visit_mut_children_with(self);
        if !recognized {
            return None;
        }
        let pure = self.config.pure
            && (matches!(helper, Some(Import::Css | Import::Helper))
                || matches!(factory, Some(Import::Styled | Import::CssProp))
                    && pure_builder(self.ast, callee));
        let configure = factory.is_some() && (self.config.display_name || self.hash.is_some());
        if let Some(t) = tagged {
            let tag = if configure {
                self.configure(t.tag(self.ast), true)
            } else {
                t.tag(self.ast)
            };
            t.set_tag(self.ast, tag);
            if self.config.transpile_template_literals {
                return Some(template::lower(self.ast, t, pure || t.pure(self.ast)));
            }
            if pure {
                t.set_pure(self.ast, true);
            }
        } else if let ExprData::CallExpression(c) = self.ast.expr_data(expr) {
            // Inserting .withConfig before ?.() would read a possibly null builder.
            if configure && !c.optional(self.ast) {
                let callee = self.configure(c.callee(self.ast), false);
                c.set_callee(self.ast, callee);
            }
            if pure {
                c.set_pure(self.ast, true);
            }
        }
        None
    }
}

// PURE covers the entire callee, including arguments to styled(), attrs()
// and withConfig(). Only the final invocation's arguments survive elimination.
fn pure_builder(ast: &Ast, mut expr: Expr) -> bool {
    loop {
        expr = match ast.expr_data(expr) {
            ExprData::IdentifierReference(_) => return true,
            ExprData::ParenthesizedExpression(p) => p.expression(ast),
            ExprData::MemberExpression(m) if !m.computed(ast) => m.object(ast),
            ExprData::CallExpression(call) => {
                for slot in call.arguments(ast).iter() {
                    let arg = ast.get_node_in_sub_range(slot);
                    let ArgumentData::Expr(value) = ast.argument_data(arg) else {
                        return false;
                    };
                    if !pure_builder_arg(ast, value) {
                        return false;
                    }
                }
                call.callee(ast)
            }
            _ => return false,
        };
    }
}

fn pure_builder_arg(ast: &Ast, expr: Expr) -> bool {
    match ast.expr_data(expr) {
        ExprData::IdentifierReference(_)
        | ExprData::StringLiteral(_)
        | ExprData::NumericLiteral(_)
        | ExprData::BooleanLiteral(_)
        | ExprData::NullLiteral(_)
        | ExprData::Function(_)
        | ExprData::ArrowFunctionExpression(_) => true,
        ExprData::ObjectExpression(obj) => obj.properties(ast).iter().all(|slot| {
            let prop = ast.get_node_in_sub_range(slot);
            prop.as_object_property(ast).is_some_and(|p| {
                !p.computed(ast)
                    && p.kind(ast) == PropertyKind::Init
                    && pure_builder_arg(ast, p.value(ast))
            })
        }),
        _ => false,
    }
}

fn member_call(ast: &Ast, mut expr: Expr) -> Option<(CallExpression, MemberExpression)> {
    while let ExprData::ParenthesizedExpression(paren) = ast.expr_data(expr) {
        expr = paren.expression(ast);
    }
    let call = expr.as_call_expression(ast)?;
    let member = call.callee(ast).as_member_expression(ast)?;
    (!member.computed(ast)).then_some((call, member))
}

fn config_key<'a>(ast: &Ast<'a>, prop: ObjectPropertyKind) -> Option<&'a str> {
    let ObjectPropertyKindData::ObjectProperty(prop) = ast.object_property_kind_data(prop) else {
        return None;
    };
    match ast.property_key_data(prop.key(ast)) {
        PropertyKeyData::IdentifierName(key) => Some(ast.get_utf8(key.name(ast))),
        PropertyKeyData::Expr(key) => ast
            .get_wtf8(key.as_string_literal(ast)?.value(ast))
            .as_str(),
    }
}

pub fn string(ast: &mut Ast, s: &str) -> StringLiteral {
    let value = ast.add_utf8(s);
    ast.string_literal(DUMMY_SP, value.into(), ast.empty_utf8())
}
fn string_prop(ast: &mut Ast, name: &str, value: &str) -> ObjectPropertyKind {
    let name = ast.add_utf8(name);
    let key = ast.identifier_name(DUMMY_SP, name);
    let value = Expr::StringLiteral(string(ast, value));
    ObjectPropertyKind::ObjectProperty(ast.object_property(
        DUMMY_SP,
        PropertyKey::IdentifierName(key),
        value,
        PropertyKind::Init,
        false,
        false,
        false,
    ))
}
pub fn member(ast: &mut Ast, object: Expr, prop: &str) -> Expr {
    let name = ast.add_utf8(prop);
    let key = ast.identifier_name(DUMMY_SP, name);
    ast.expr_member_expression(
        DUMMY_SP,
        object,
        PropertyKey::IdentifierName(key),
        false,
        false,
    )
}
pub fn call(ast: &mut Ast, callee: Expr, arg: Expr) -> Expr {
    let args = ast.add_sub_range([Argument::Expr(arg)]);
    ast.expr_call_expression(DUMMY_SP, callee, None, args, false)
}
