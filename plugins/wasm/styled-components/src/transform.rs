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

    fn configure_call(&mut self, callee: Expr) -> Expr {
        let Some((call, member)) = member_call(self.ast, callee) else {
            return self.configure(callee, None);
        };
        let direct = key_name(self.ast, member.property(self.ast)) == Some("withConfig");
        let config = if direct {
            Some(call)
        } else {
            member_call(self.ast, member.object(self.ast))
                .filter(|(_, inner)| {
                    key_name(self.ast, inner.property(self.ast)) == Some("withConfig")
                })
                .map(|(call, _)| call)
        };
        let existing = config.and_then(|c| mergeable_config(self.ast, c));
        // Upstream skips a direct withConfig(options)(styles), but an attrs
        // application is a new outer call: append config if we can't merge it.
        if direct && existing.is_none() {
            callee
        } else {
            self.configure(callee, existing)
        }
    }

    fn configure(&mut self, callee: Expr, existing: Option<ObjectExpression>) -> Expr {
        let mut props: Vec<_> = existing
            .into_iter()
            .flat_map(|o| {
                o.properties(self.ast)
                    .iter()
                    .map(|s| self.ast.get_node_in_sub_range(s))
            })
            .collect();
        if self.config.display_name {
            let name = self.display_name();
            props.push(string_prop(self.ast, "displayName", &name));
        }
        if let Some(hash) = self.hash {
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
        let styled = self.bindings.is_styled(self.ast, callee);
        let helper = self.bindings.import(self.ast, callee);
        let recognized = styled
            || matches!(
                helper,
                Some(Import::Css | Import::Helper | Import::InjectGlobal)
            );
        if let Some(t) = tagged
            && recognized
            && self.config.minify
        {
            template::minify(self.ast, t.quasi(self.ast));
        }
        expr.visit_mut_children_with(self);
        if !recognized {
            return None;
        }
        let pure =
            self.config.pure && (styled || matches!(helper, Some(Import::Css | Import::Helper)));
        let configure = styled && (self.config.display_name || self.hash.is_some());
        if let Some(t) = tagged {
            // Like upstream, chain generated config onto a tag; only the call form
            // merges properties into an existing withConfig object.
            let tag = if configure {
                self.configure(t.tag(self.ast), None)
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
            if configure {
                let callee = self.configure_call(c.callee(self.ast));
                c.set_callee(self.ast, callee);
            }
            if pure {
                c.set_pure(self.ast, true);
            }
        }
        None
    }
}

fn member_call(ast: &Ast, expr: Expr) -> Option<(CallExpression, MemberExpression)> {
    let call = expr.as_call_expression(ast)?;
    let member = call.callee(ast).as_member_expression(ast)?;
    (!member.computed(ast)).then_some((call, member))
}

fn mergeable_config(ast: &Ast, call: CallExpression) -> Option<ObjectExpression> {
    let obj = first_arg(ast, call)?.as_object_expression(ast)?;
    let already_named = obj.properties(ast).iter().any(|slot| {
        let prop = ast.get_node_in_sub_range(slot);
        let ObjectPropertyKindData::ObjectProperty(prop) = ast.object_property_kind_data(prop)
        else {
            return false;
        };
        !prop.shorthand(ast)
            && matches!(
                key_name(ast, prop.key(ast)),
                Some("displayName" | "componentId")
            )
    });
    (!already_named).then_some(obj)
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
    ast.expr_call_expression(DUMMY_SP, callee, None, args, false, false)
}
