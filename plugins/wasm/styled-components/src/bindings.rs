use rustc_hash::FxHashMap;
use swc_next_ecma_ast::*;
use swc_next_ecma_semantic::Semantic;

use crate::Config;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Import {
    Styled,
    Namespace,
    Require,
    Css,
    Helper,
    InjectGlobal,
}

fn exported(name: &str) -> Option<Import> {
    Some(match name {
        "default" | "styled" => Import::Styled,
        "css" => Import::Css,
        "createGlobalStyle" | "keyframes" | "useTheme" | "withTheme" => Import::Helper,
        "injectGlobal" => Import::InjectGlobal,
        _ => return None,
    })
}

#[derive(Default)]
pub struct Inputs {
    imports: Vec<(BindingIdentifier, Import)>,
    requires: Vec<(BindingIdentifier, IdentifierReference)>,
    pub css_prop: bool,
}

impl Inputs {
    pub fn collect(ast: &Ast, config: &Config) -> Self {
        let matches = |source: StringLiteral| {
            let Some(source) = ast.get_wtf8(source.value(ast)).as_str() else {
                return false;
            };
            if config.top_level_import_paths.is_empty() {
                source == "styled-components" || source.starts_with("styled-components/")
            } else {
                config.top_level_import_paths.iter().any(|s| s == source)
            }
        };
        let mut inputs = Self::default();
        for (id, kind) in ast.node_kinds().iter_enumerated() {
            match kind {
                NodeKind::ImportDeclaration => {
                    let NodeKindData::ImportDeclaration(d) = ast.kind_data(id) else {
                        unreachable!()
                    };
                    if d.import_kind(ast) != ImportOrExportKind::Value || !matches(d.source(ast)) {
                        continue;
                    }
                    for slot in d.specifiers(ast).iter() {
                        match ast.import_declaration_specifier_data(ast.get_node_in_sub_range(slot))
                        {
                            ImportDeclarationSpecifierData::ImportDefaultSpecifier(s) => {
                                inputs.imports.push((s.local(ast), Import::Styled))
                            }
                            ImportDeclarationSpecifierData::ImportNamespaceSpecifier(s) => {
                                inputs.imports.push((s.local(ast), Import::Namespace))
                            }
                            ImportDeclarationSpecifierData::ImportSpecifier(s)
                                if s.import_kind(ast) == ImportOrExportKind::Value =>
                            {
                                let name = match ast.module_export_name_data(s.imported(ast)) {
                                    ModuleExportNameData::IdentifierName(i) => {
                                        Some(ast.get_utf8(i.name(ast)))
                                    }
                                    ModuleExportNameData::StringLiteral(l) => {
                                        ast.get_wtf8(l.value(ast)).as_str()
                                    }
                                };
                                if let Some(kind) = name.and_then(exported) {
                                    inputs.imports.push((s.local(ast), kind));
                                }
                            }
                            _ => {}
                        }
                    }
                }
                NodeKind::VariableDeclarator => {
                    let NodeKindData::VariableDeclarator(d) = ast.kind_data(id) else {
                        unreachable!()
                    };
                    if let BindingPatternData::BindingIdentifier(local) =
                        ast.binding_pattern_data(d.id(ast))
                        && let Some(ExprData::CallExpression(c)) =
                            d.init(ast).map(|e| ast.expr_data(e))
                        && let ExprData::IdentifierReference(i) = ast.expr_data(c.callee(ast))
                        && ast.get_utf8(i.name(ast)) == "require"
                        && c.arguments(ast).len() == 1
                        && let Some(ExprData::StringLiteral(lit)) =
                            first_arg(ast, c).map(|e| ast.expr_data(e))
                        && matches(lit)
                    {
                        inputs.requires.push((local, i));
                    }
                }
                NodeKind::JsxAttribute if config.css_prop && !inputs.css_prop => {
                    let NodeKindData::JsxAttribute(attr) = ast.kind_data(id) else {
                        unreachable!()
                    };
                    if let JsxAttributeNameData::JsxIdentifier(name) =
                        ast.jsx_attribute_name_data(attr.name(ast))
                    {
                        inputs.css_prop = ast.get_utf8(name.name(ast)) == "css";
                    }
                }
                _ => {}
            }
        }
        inputs
    }
    pub fn is_empty(&self) -> bool {
        self.imports.is_empty() && self.requires.is_empty() && !self.css_prop
    }
}

#[derive(Default)]
pub struct Bindings<'a> {
    references: FxHashMap<NodeId, Import>,
    pub factory: Option<(&'a str, Import)>,
}

impl<'a> Bindings<'a> {
    pub fn resolve(ast: &Ast<'a>, semantic: &Semantic, mut inputs: Inputs, scope: ScopeId) -> Self {
        let mut bindings = Self::default();
        let mut required = false;
        for (local, require) in inputs.requires {
            if semantic
                .reference_of(require.node_id())
                .is_some_and(|r| semantic.reference(r).symbol.is_none())
            {
                inputs.imports.push((local, Import::Require));
                required = true;
            }
        }
        for (local, kind) in inputs.imports {
            let Some(symbol) = semantic.symbol_of(local.node_id()) else {
                continue;
            };
            for &id in semantic.uses(symbol) {
                bindings
                    .references
                    .insert(semantic.reference(id).node, kind);
            }
            if matches!(kind, Import::Styled | Import::Namespace | Import::Require)
                && semantic.scope_of_symbol(symbol) == scope
                && (bindings.factory.is_none() || kind == Import::Styled)
            {
                bindings.factory = Some((ast.get_utf8(local.name(ast)), kind));
            }
        }
        if required {
            for entry in semantic.iter_references() {
                if entry.reference.symbol.is_none()
                    && let NodeKindData::IdentifierReference(i) =
                        ast.kind_data(entry.reference.node)
                    && let Some(kind) = exported(ast.get_utf8(i.name(ast)))
                {
                    bindings.references.insert(i.node_id(), kind);
                }
            }
        }
        bindings
    }

    pub fn is_empty(&self) -> bool {
        self.references.is_empty() && self.factory.is_none()
    }

    pub fn record_factory(&mut self, expr: Expr, kind: Import) {
        self.references.insert(expr.node_id(), kind);
    }

    pub fn import(&self, ast: &Ast, expr: Expr) -> Option<Import> {
        if let Some(&kind) = self.references.get(&expr.node_id()) {
            return Some(kind);
        }
        match ast.expr_data(expr) {
            ExprData::MemberExpression(m) if !m.computed(ast) => {
                let kind = self.references.get(&m.object(ast).node_id())?;
                let name = key_name(ast, m.property(ast))?;
                if matches!(kind, Import::Namespace | Import::Require | Import::Styled)
                    && name == "default"
                {
                    Some(Import::Styled)
                } else {
                    None
                }
            }
            ExprData::ParenthesizedExpression(p) => self.import(ast, p.expression(ast)),
            _ => None,
        }
    }

    pub fn is_styled(&self, ast: &Ast, tag: Expr) -> bool {
        match ast.expr_data(tag) {
            ExprData::MemberExpression(m) if !m.computed(ast) => {
                !matches!(
                    key_name(ast, m.property(ast)).and_then(exported),
                    Some(Import::Css | Import::Helper | Import::InjectGlobal | Import::Styled)
                ) && matches!(
                    self.import(ast, m.object(ast)),
                    Some(Import::Styled | Import::Namespace)
                )
            }
            ExprData::CallExpression(c) => {
                matches!(
                    self.import(ast, c.callee(ast)),
                    Some(Import::Styled | Import::Namespace)
                ) || matches!(ast.expr_data(c.callee(ast)), ExprData::MemberExpression(m) if !m.computed(ast) && self.is_styled(ast, m.object(ast)))
            }
            ExprData::ParenthesizedExpression(p) => self.is_styled(ast, p.expression(ast)),
            _ => false,
        }
    }
}

pub fn key_name<'a>(ast: &Ast<'a>, key: PropertyKey) -> Option<&'a str> {
    match ast.property_key_data(key) {
        PropertyKeyData::IdentifierName(n) => Some(ast.get_utf8(n.name(ast))),
        _ => None,
    }
}

pub fn first_arg(ast: &Ast, call: CallExpression) -> Option<Expr> {
    match ast.argument_data(call.arguments(ast).get_node(ast, 0)?) {
        ArgumentData::Expr(e) => Some(e),
        _ => None,
    }
}
