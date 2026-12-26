//! Global expression replacement pass (`define`), ported from SWC's `inline_globals`.
//!
//! SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_optimization/src/inline_globals.rs#L19>.

use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::*;
use swc_next_ecma_parser::{
    FragmentContext, NoTokenParserConfig, Options as ParserOptions, Parser,
};

use crate::common::resolver::context::Resolver;

/// Pre-validated options for replacing unshadowed global identifiers, static
/// property chains, and `typeof` expressions with parsed JavaScript expressions.
///
/// Construct via [`DefineOptions::new`] to validate all keys and replacement
/// expressions before transforming an AST.
#[derive(Debug, Default, Clone, PartialEq, Eq, Hash)]
pub struct DefineOptions {
    entries: Vec<DefineEntry>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct DefineEntry {
    key: DefineKey,
    value: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum ChainRoot {
    Ident(String),
    ImportMeta,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
struct MemberChainKey {
    root: ChainRoot,
    /// Property segments after the root (empty only for bare `import.meta`).
    properties: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
enum DefineKey {
    Ident(String),
    MemberChain(MemberChainKey),
    TypeofIdent(String),
    TypeofChain(MemberChainKey),
}

impl DefineOptions {
    /// Parses and validates all define keys and replacement expression strings.
    ///
    /// Returns all key/value validation diagnostics if any entry is invalid.
    ///
    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc/src/config/mod.rs#L2306>.
    pub fn new<K, V>(defines: impl IntoIterator<Item = (K, V)>) -> Result<Self, Vec<Diagnostic>>
    where
        K: AsRef<str>,
        V: Into<String>,
    {
        let tmp_allocator = Allocator::default();
        let mut diagnostics = Vec::new();
        let mut entries = Vec::new();

        for (raw_key, raw_value) in defines {
            let raw_key = raw_key.as_ref();
            let raw_value = raw_value.into();
            let key = parse_define_key(&tmp_allocator, raw_key, &mut diagnostics);
            let value_ok =
                validate_define_value(&tmp_allocator, raw_key, &raw_value, &mut diagnostics);
            if let Some(key) = key
                && value_ok
            {
                entries.push(DefineEntry {
                    key,
                    value: raw_value,
                });
            }
        }

        if diagnostics.is_empty() {
            Ok(Self { entries })
        } else {
            Err(diagnostics)
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Runs the global expression replacement pass on `ast`.
///
/// Returns `true` when at least one expression was replaced, signaling callers
/// to update `Resolver` feature tracking before downstream lowering passes run.
///
/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_optimization/src/inline_globals.rs#L19>.
pub(crate) fn inline_globals(
    ast: &mut Ast<'_>,
    resolver: &Resolver,
    options: &DefineOptions,
) -> bool {
    if options.is_empty() {
        return false;
    }

    let mut globals = FxHashMap::default();
    let mut member_chains = FxHashMap::default();
    let mut member_last_props = FxHashSet::default();
    let mut has_bare_import_meta = false;
    let mut typeof_idents = FxHashMap::default();
    let mut typeof_chains = FxHashMap::default();

    for (index, entry) in options.entries.iter().enumerate() {
        match &entry.key {
            DefineKey::Ident(name) => {
                globals.insert(name.as_str(), index);
            }
            DefineKey::MemberChain(chain) => {
                if let Some(last) = chain.properties.last() {
                    member_last_props.insert(last.as_str());
                } else {
                    has_bare_import_meta = true;
                }
                member_chains.insert(chain, index);
            }
            DefineKey::TypeofIdent(name) => {
                typeof_idents.insert(name.as_str(), index);
            }
            DefineKey::TypeofChain(chain) => {
                typeof_chains.insert(chain, index);
            }
        }
    }

    let bindings = collect_decls(ast, resolver);
    let program = ast.root_program();
    let mut visitor = InlineGlobals {
        ast,
        resolver,
        entries: &options.entries,
        imported: vec![None; options.entries.len()],
        globals,
        member_chains,
        member_last_props,
        has_bare_import_meta,
        typeof_idents,
        typeof_chains,
        bindings,
        active_entries: Vec::new(),
        changed: false,
    };
    program.visit_mut_with(&mut visitor);
    visitor.changed
}

fn parse_expression_source<'a>(
    allocator: &'a Allocator,
    source: &'a str,
) -> Result<AstCtx<'a>, Vec<Diagnostic>> {
    let options = ParserOptions {
        source_type: SourceType::Module,
        lang: Lang::Js,
        ..ParserOptions::default()
    };
    Parser::init(allocator, source, options, NoTokenParserConfig)
        .parse_expression_fragment(FragmentContext::TopLevel)
}

fn invalid_define_diagnostic(title: &'static str, help: String) -> Diagnostic {
    let mut diagnostic = Diagnostic::error(title, DUMMY_SP);
    diagnostic.help = Some(help.into());
    diagnostic
}

fn parse_define_key(
    allocator: &Allocator,
    raw_key: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> Option<DefineKey> {
    if raw_key.trim().is_empty() {
        diagnostics.push(invalid_define_diagnostic(
            "Invalid define key",
            "define key must not be empty".to_string(),
        ));
        return None;
    }

    let parsed = match parse_expression_source(allocator, raw_key) {
        Ok(ctx) => ctx,
        Err(errors) => {
            let detail = errors
                .first()
                .map(|d| d.message.as_ref())
                .unwrap_or("invalid syntax");
            diagnostics.push(invalid_define_diagnostic(
                "Invalid define key",
                format!("`{raw_key}` is not a valid define key: {detail}"),
            ));
            return None;
        }
    };

    parsed.with(|ast| {
        let root = ast.root_expression();
        match ast.expr_data(root) {
            ExprData::IdentifierReference(id) => {
                Some(DefineKey::Ident(ast.get_utf8(id.name(ast)).to_string()))
            }
            ExprData::MetaProperty(meta) if is_import_meta(ast, meta) => {
                Some(DefineKey::MemberChain(MemberChainKey {
                    root: ChainRoot::ImportMeta,
                    properties: Vec::new(),
                }))
            }
            ExprData::MemberExpression(_) => {
                let Some((chain, _)) = extract_member_chain(ast, root) else {
                    diagnostics.push(invalid_define_diagnostic(
                        "Invalid define key",
                        format!(
                            "`{raw_key}` must be an identifier, static property chain, or `typeof` expression"
                        ),
                    ));
                    return None;
                };
                Some(DefineKey::MemberChain(chain))
            }
            ExprData::UnaryExpression(unary) if unary.operator(ast) == UnaryOperator::Typeof => {
                let arg = unary.argument(ast);
                match ast.expr_data(arg) {
                    ExprData::IdentifierReference(id) => Some(DefineKey::TypeofIdent(
                        ast.get_utf8(id.name(ast)).to_string(),
                    )),
                    ExprData::MetaProperty(meta) if is_import_meta(ast, meta) => {
                        Some(DefineKey::TypeofChain(MemberChainKey {
                            root: ChainRoot::ImportMeta,
                            properties: Vec::new(),
                        }))
                    }
                    ExprData::MemberExpression(_) => {
                        let Some((chain, _)) = extract_member_chain(ast, arg) else {
                            diagnostics.push(invalid_define_diagnostic(
                                "Invalid define key",
                                format!(
                                    "`{raw_key}` must apply `typeof` to an identifier or static property chain"
                                ),
                            ));
                            return None;
                        };
                        Some(DefineKey::TypeofChain(chain))
                    }
                    _ => {
                        diagnostics.push(invalid_define_diagnostic(
                            "Invalid define key",
                            format!(
                                "`{raw_key}` must apply `typeof` to an identifier or static property chain"
                            ),
                        ));
                        None
                    }
                }
            }
            _ => {
                diagnostics.push(invalid_define_diagnostic(
                    "Invalid define key",
                    format!(
                        "`{raw_key}` must be an identifier, static property chain, or `typeof` expression"
                    ),
                ));
                None
            }
        }
    })
}

/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc/src/config/mod.rs#L2311>.
fn validate_define_value(
    allocator: &Allocator,
    raw_key: &str,
    raw_value: &str,
    diagnostics: &mut Vec<Diagnostic>,
) -> bool {
    match parse_expression_source(allocator, raw_value) {
        Ok(_) => true,
        Err(errors) => {
            let detail = errors
                .first()
                .map(|d| d.message.as_ref())
                .unwrap_or("invalid syntax");
            diagnostics.push(invalid_define_diagnostic(
                "Invalid define value",
                format!("define value for `{raw_key}` is not a valid expression: {detail}"),
            ));
            false
        }
    }
}

fn is_import_meta<B>(ast: &Ast<'_, B>, meta: MetaProperty<B>) -> bool {
    ast.get_utf8(meta.meta(ast).name(ast)) == "import"
        && ast.get_utf8(meta.property(ast).name(ast)) == "meta"
}

fn member_static_property<'a, B>(ast: &Ast<'a, B>, member: MemberExpression<B>) -> Option<&'a str> {
    if member.optional(ast) {
        return None;
    }
    if member.computed(ast) {
        let PropertyKeyData::Expr(expr) = ast.property_key_data(member.property(ast)) else {
            return None;
        };
        let ExprData::StringLiteral(str_lit) = ast.expr_data(expr) else {
            return None;
        };
        ast.get_wtf8(str_lit.value(ast)).as_str()
    } else {
        let PropertyKeyData::IdentifierName(ident) = ast.property_key_data(member.property(ast))
        else {
            return None;
        };
        Some(ast.get_utf8(ident.name(ast)))
    }
}

fn extract_member_chain<B>(
    ast: &Ast<'_, B>,
    mut expr: Expr<B>,
) -> Option<(MemberChainKey, Option<NodeId<B>>)> {
    let mut properties = Vec::new();
    loop {
        match ast.expr_data(expr) {
            ExprData::MemberExpression(member) => {
                let prop = member_static_property(ast, member)?;
                properties.push(prop.to_string());
                expr = member.object(ast);
            }
            ExprData::ParenthesizedExpression(paren) => {
                expr = paren.expression(ast);
            }
            ExprData::IdentifierReference(id) => {
                properties.reverse();
                return Some((
                    MemberChainKey {
                        root: ChainRoot::Ident(ast.get_utf8(id.name(ast)).to_string()),
                        properties,
                    },
                    Some(id.node_id()),
                ));
            }
            ExprData::MetaProperty(meta) if is_import_meta(ast, meta) => {
                properties.reverse();
                return Some((
                    MemberChainKey {
                        root: ChainRoot::ImportMeta,
                        properties,
                    },
                    None,
                ));
            }
            _ => return None,
        }
    }
}

/// Collects symbols of all binding identifiers still present in the AST.
///
/// Running after TypeScript erasure ensures stripped ambient `declare` bindings
/// do not prevent global replacement (SWC issue #10831).
///
/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_optimization/src/inline_globals.rs#L166>.
fn collect_decls(ast: &Ast<'_>, resolver: &Resolver) -> FxHashSet<SymbolId> {
    struct DeclCollector<'a, 'ast> {
        ast: &'a Ast<'ast>,
        resolver: &'a Resolver,
        bindings: FxHashSet<SymbolId>,
    }

    impl<'ast> Visit<'ast> for DeclCollector<'_, 'ast> {
        const VISIT_TS_TYPES: bool = false;
        fn ast(&self) -> &Ast<'ast> {
            self.ast
        }

        fn visit_binding_identifier(&mut self, node: BindingIdentifier) {
            if let Some(symbol) = self.resolver.symbol(node.node_id()) {
                self.bindings.insert(symbol);
            }
        }
    }

    let mut collector = DeclCollector {
        ast,
        resolver,
        bindings: FxHashSet::default(),
    };
    ast.root_program().visit_with(&mut collector);
    collector.bindings
}

/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_optimization/src/inline_globals.rs#L41>.
struct InlineGlobals<'a, 'ast, 'o> {
    ast: &'a mut Ast<'ast>,
    resolver: &'a Resolver,
    entries: &'o [DefineEntry],
    imported: Vec<Option<Expr>>,
    globals: FxHashMap<&'o str, usize>,
    member_chains: FxHashMap<&'o MemberChainKey, usize>,
    member_last_props: FxHashSet<&'o str>,
    has_bare_import_meta: bool,
    typeof_idents: FxHashMap<&'o str, usize>,
    typeof_chains: FxHashMap<&'o MemberChainKey, usize>,
    bindings: FxHashSet<SymbolId>,
    active_entries: Vec<usize>,
    changed: bool,
}

impl<'ast> InlineGlobals<'_, 'ast, '_> {
    #[inline]
    fn is_declared(&self, node: NodeId) -> bool {
        self.resolver
            .symbol(node)
            .is_some_and(|symbol| self.bindings.contains(&symbol))
    }

    fn expand_entry(&mut self, index: usize) -> Option<Expr> {
        if self.active_entries.contains(&index) {
            return None;
        }
        let replacement = if let Some(cached) = self.imported[index] {
            cached.clone_in(self.ast)
        } else {
            let tmp_allocator = Allocator::default();
            let parsed = parse_expression_source(&tmp_allocator, &self.entries[index].value)
                .expect("define expression was validated by DefineOptions::new");
            let ast = &mut *self.ast;
            let imported = parsed.with(|src| src.root_expression().clone_into_ast(src, ast));
            self.imported[index] = Some(imported);
            imported.clone_in(self.ast)
        };
        self.changed = true;
        self.active_entries.push(index);
        let expanded = self.visit_mut_expr(replacement).unwrap_or(replacement);
        self.active_entries.pop();
        Some(expanded)
    }

    fn match_member_chain(&self, expr: Expr) -> Option<usize> {
        if self.member_chains.is_empty() {
            return None;
        }
        match self.ast.expr_data(expr) {
            ExprData::MetaProperty(meta) => {
                if !self.has_bare_import_meta || !is_import_meta(self.ast, meta) {
                    return None;
                }
                self.member_chains
                    .get(&MemberChainKey {
                        root: ChainRoot::ImportMeta,
                        properties: Vec::new(),
                    })
                    .copied()
            }
            ExprData::MemberExpression(member) => {
                let last_prop = member_static_property(self.ast, member)?;
                if !self.member_last_props.contains(last_prop) {
                    return None;
                }
                let (chain, root_id) = extract_member_chain(self.ast, expr)?;
                if root_id.is_some_and(|id| self.is_declared(id)) {
                    return None;
                }
                self.member_chains.get(&chain).copied()
            }
            _ => None,
        }
    }

    fn match_typeof(&self, arg: Expr) -> Option<usize> {
        let mut inner = arg;
        while let ExprData::ParenthesizedExpression(paren) = self.ast.expr_data(inner) {
            inner = paren.expression(self.ast);
        }
        match self.ast.expr_data(inner) {
            ExprData::IdentifierReference(id) => {
                if self.typeof_idents.is_empty() || self.is_declared(id.node_id()) {
                    return None;
                }
                let name = self.ast.get_utf8(id.name(self.ast));
                self.typeof_idents.get(name).copied()
            }
            ExprData::MetaProperty(meta) => {
                if self.typeof_chains.is_empty() || !is_import_meta(self.ast, meta) {
                    return None;
                }
                self.typeof_chains
                    .get(&MemberChainKey {
                        root: ChainRoot::ImportMeta,
                        properties: Vec::new(),
                    })
                    .copied()
            }
            ExprData::MemberExpression(_) => {
                if self.typeof_chains.is_empty() {
                    return None;
                }
                let (chain, root_id) = extract_member_chain(self.ast, inner)?;
                if root_id.is_some_and(|id| self.is_declared(id)) {
                    return None;
                }
                self.typeof_chains.get(&chain).copied()
            }
            _ => None,
        }
    }

    /// Visits the receiver of a write or `delete` target without replacing
    /// static identifier/member chains that serve as the mutation target.
    fn visit_mut_target_expr(&mut self, expr: Expr) -> Option<Expr> {
        match self.ast.expr_data(expr) {
            ExprData::IdentifierReference(_) | ExprData::MetaProperty(_) => None,
            ExprData::MemberExpression(member) => {
                let object = member.object(self.ast);
                if let Some(new_object) = self.visit_mut_target_expr(object) {
                    member.set_object(self.ast, new_object);
                }
                if member.computed(self.ast) {
                    let prop = member.property(self.ast);
                    if let Some(new_prop) = self.visit_mut_property_key(prop) {
                        member.set_property(self.ast, new_prop);
                    }
                }
                None
            }
            ExprData::ParenthesizedExpression(paren) => {
                let inner = paren.expression(self.ast);
                if let Some(new_inner) = self.visit_mut_target_expr(inner) {
                    paren.set_expression(self.ast, new_inner);
                }
                None
            }
            _ => self.visit_mut_expr(expr),
        }
    }
}

/// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_optimization/src/inline_globals.rs#L59>.
impl<'ast> VisitMut<'ast> for InlineGlobals<'_, 'ast, '_> {
    const VISIT_TS_TYPES: bool = false;
    fn ast(&mut self) -> &mut Ast<'ast> {
        self.ast
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_optimization/src/inline_globals.rs#L65>.
    fn visit_mut_expr(&mut self, node: Expr) -> Option<Expr> {
        match self.ast.expr_data(node) {
            ExprData::IdentifierReference(id) => {
                if self.is_declared(id.node_id()) {
                    return None;
                }
                let index = self
                    .globals
                    .get(self.ast.get_utf8(id.name(self.ast)))
                    .copied()?;
                return self.expand_entry(index);
            }
            ExprData::UnaryExpression(unary) => match unary.operator(self.ast) {
                UnaryOperator::Typeof => {
                    let arg = unary.argument(self.ast);
                    if let Some(index) = self.match_typeof(arg)
                        && let Some(replacement) = self.expand_entry(index)
                    {
                        return Some(replacement);
                    }
                }
                UnaryOperator::Delete => {
                    let arg = unary.argument(self.ast);
                    if let Some(new_arg) = self.visit_mut_target_expr(arg) {
                        unary.set_argument(self.ast, new_arg);
                    }
                    return None;
                }
                _ => {}
            },
            ExprData::MemberExpression(_) | ExprData::MetaProperty(_) => {
                if let Some(index) = self.match_member_chain(node)
                    && let Some(replacement) = self.expand_entry(index)
                {
                    return Some(replacement);
                }
            }
            _ => {}
        }

        node.visit_mut_children_with(self)
    }

    fn visit_mut_simple_assignment_target(
        &mut self,
        node: SimpleAssignmentTarget,
    ) -> Option<SimpleAssignmentTarget> {
        if let SimpleAssignmentTargetData::MemberExpression(member) =
            self.ast.simple_assignment_target_data(node)
        {
            let object = member.object(self.ast);
            if let Some(new_object) = self.visit_mut_target_expr(object) {
                member.set_object(self.ast, new_object);
            }
            if member.computed(self.ast) {
                let prop = member.property(self.ast);
                if let Some(new_prop) = self.visit_mut_property_key(prop) {
                    member.set_property(self.ast, new_prop);
                }
            }
            return None;
        }
        node.visit_mut_children_with(self)
    }

    /// SWC: <https://github.com/swc-project/swc/blob/21ef54a5bf2b4d616df0c61ce134c9d3e81b9432/crates/swc_ecma_transforms_optimization/src/inline_globals.rs#L176>.
    fn visit_mut_object_property(&mut self, node: ObjectProperty) -> Option<ObjectProperty> {
        if node.shorthand(self.ast) {
            let value = node.value(self.ast);
            if let Some(replacement) = self.visit_mut_expr(value) {
                node.set_value(self.ast, replacement);
                node.set_shorthand(self.ast, false);
            }
            return None;
        }
        node.visit_mut_children_with(self)
    }
}
