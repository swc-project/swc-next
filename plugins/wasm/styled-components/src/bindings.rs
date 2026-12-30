use rustc_hash::FxHashMap;
use swc_next_ecma_ast::*;
use swc_next_ecma_semantic::Semantic;

use crate::Config;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Import {
    Styled,
    GlobalStyled,
    Namespace,
    Require(BindingIdentifier),
    CssProp,
    Css,
    Helper,
    Effectful,
}

fn exported(name: &str) -> Option<Import> {
    Some(match name {
        "default" | "styled" => Import::Styled,
        "css" => Import::Css,
        "createGlobalStyle" | "keyframes" | "withTheme" => Import::Helper,
        "injectGlobal" | "useTheme" => Import::Effectful,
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
                inputs.imports.push((local, Import::Require(local)));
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
            if matches!(
                kind,
                Import::Styled | Import::Namespace | Import::Require(_)
            ) && semantic.scope_of_symbol(symbol) == scope
                && (bindings.factory.is_none() || kind == Import::Styled)
            {
                bindings.factory = Some((ast.get_utf8(local.name(ast)), kind));
            }
        }
        if required {
            // The upstream CommonJS transform also handles a free `styled`.
            // It does not prove that this name, or any helper, is imported.
            for entry in semantic.iter_references() {
                if entry.reference.symbol.is_none()
                    && let NodeKindData::IdentifierReference(i) =
                        ast.kind_data(entry.reference.node)
                    && ast.get_utf8(i.name(ast)) == "styled"
                {
                    bindings
                        .references
                        .insert(i.node_id(), Import::GlobalStyled);
                }
            }
        }
        bindings
    }

    pub fn is_empty(&self) -> bool {
        self.references.is_empty() && self.factory.is_none()
    }

    pub fn record_css_prop(&mut self, builder: Expr) {
        self.references.insert(builder.node_id(), Import::CssProp);
    }

    pub fn import(&self, ast: &Ast, expr: Expr) -> Option<Import> {
        if let Some(&kind) = self.references.get(&expr.node_id()) {
            return Some(kind);
        }
        match ast.expr_data(expr) {
            ExprData::MemberExpression(m) if !m.computed(ast) => {
                let kind = self.references.get(&m.object(ast).node_id())?;
                let name = key_name(ast, m.property(ast))?;
                match (kind, name) {
                    (Import::Namespace | Import::Require(_), "default" | "styled")
                    | (Import::Styled, "default") => Some(Import::Styled),
                    _ => None,
                }
            }
            ExprData::ParenthesizedExpression(p) => self.import(ast, p.expression(ast)),
            _ => None,
        }
    }

    pub fn styled_factory(&self, ast: &Ast, tag: Expr) -> Option<Import> {
        let factory = |expr| {
            self.import(ast, expr)
                .filter(|kind| matches!(kind, Import::Styled | Import::GlobalStyled))
        };
        match ast.expr_data(tag) {
            ExprData::MemberExpression(m)
                if !m.computed(ast)
                    && key_name(ast, m.property(ast)).and_then(exported).is_none() =>
            {
                factory(m.object(ast))
            }
            ExprData::CallExpression(c) => factory(c.callee(ast)).or_else(|| {
                let m = c.callee(ast).as_member_expression(ast)?;
                if m.computed(ast) {
                    return None;
                }
                self.styled_factory(ast, m.object(ast))
            }),
            ExprData::ParenthesizedExpression(p) => self.styled_factory(ast, p.expression(ast)),
            _ => None,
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
