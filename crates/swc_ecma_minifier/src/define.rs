//! Global expression replacement pass (`define`), matching `transformer.define`.
//!
//! Replaces unshadowed global identifiers, static property chains (including
//! `import.meta.*` and computed string keys), and `typeof` expressions with
//! parsed JavaScript expressions before compression and mangling.
//!
//! ```js
//! // Before (define: { "process.env.NODE_ENV": '"production"' })
//! if (process.env.NODE_ENV !== "production") devCheck();
//!
//! // After (then folded and removed by dead_code)
//! if ("production" !== "production") devCheck();
//! ```

use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::*;
use swc_next_ecma_parser::{
    FragmentContext, NoTokenParserConfig, Options as ParserOptions, Parser,
};
use swc_next_ecma_semantic::{AnalyzeOptions, analyze};

use crate::{dynamic::DynamicScopes, id_set::IdSet};

/// Pre-validated options for replacing unshadowed global identifiers, static
/// property chains, and `typeof` expressions with parsed JavaScript expressions.
///
/// Construct via [`DefineOptions::new`] to validate all keys and replacement
/// expressions before minifying an AST.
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

    /// Returns `true` when there are no define entries.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// Runs the global expression replacement pass on `ast`.
pub(crate) fn inline_globals(ast: &mut AstCtx<'_>, options: &DefineOptions) -> bool {
    if options.is_empty() {
        return false;
    }

    let blocked_refs = collect_blocked_refs(ast);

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

    // SAFETY: Replacement nodes are cloned into `ast` and all handles stay
    // within this AST.
    let ast = unsafe { ast.ast_mut() };
    let program = ast.root_program();
    let mut visitor = InlineGlobals {
        ast,
        entries: &options.entries,
        imported: vec![None; options.entries.len()],
        globals,
        member_chains,
        member_last_props,
        has_bare_import_meta,
        typeof_idents,
        typeof_chains,
        blocked_refs,
        active_entries: Vec::new(),
        changed: false,
    };
    program.visit_mut_with(&mut visitor);
    visitor.changed
}

/// Collects reference node IDs that are locally declared or shadowed by
/// dynamic lookup (`with` / direct `eval`).
fn collect_blocked_refs(ast_ctx: &AstCtx<'_>) -> IdSet<NodeId> {
    let (ast_ctx, semantic) = analyze(ast_ctx, AnalyzeOptions::default())
        .semantic
        .into_parts();
    // SAFETY: `collect_blocked_refs` only reads handles from `ast_ctx` and its
    // fresh semantic model.
    let ast = unsafe { ast_ctx.ast() };
    let mut dynamic = DynamicScopes::from_with_scopes(&semantic);
    let ref_names = semantic.reference_names();
    let mut has_eval_ref = false;
    for entry in semantic.iter_references() {
        let reference = entry.reference;
        if reference.symbol.is_none()
            && reference.flags.is_read()
            && ref_names[entry.id].len() == 4
            && ast.get_utf8(ref_names[entry.id]) == "eval"
        {
            has_eval_ref = true;
            break;
        }
    }
    if !has_eval_ref {
        has_eval_ref = semantic
            .symbol_names()
            .iter_enumerated()
            .any(|(sym, &name)| {
                name.len() == 4
                    && ast.get_wtf8(name).as_bytes() == b"eval"
                    && semantic
                        .uses(sym)
                        .iter()
                        .any(|&id| semantic.reference(id).flags.is_read())
            });
    }
    if has_eval_ref {
        dynamic.collect_eval_calls(ast, &semantic);
    }

    let mut blocked = IdSet::default();
    let has_dynamic = !dynamic.is_empty();
    for entry in semantic.iter_references() {
        let reference = entry.reference;
        if reference.symbol.is_some() || (has_dynamic && dynamic.shadows(reference.scope)) {
            blocked.insert(reference.node);
        }
    }
    blocked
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

struct InlineGlobals<'a, 'ast, 'o> {
    ast: &'a mut Ast<'ast>,
    entries: &'o [DefineEntry],
    imported: Vec<Option<Expr>>,
    globals: FxHashMap<&'o str, usize>,
    member_chains: FxHashMap<&'o MemberChainKey, usize>,
    member_last_props: FxHashSet<&'o str>,
    has_bare_import_meta: bool,
    typeof_idents: FxHashMap<&'o str, usize>,
    typeof_chains: FxHashMap<&'o MemberChainKey, usize>,
    blocked_refs: IdSet<NodeId>,
    active_entries: Vec<usize>,
    changed: bool,
}

impl<'ast> InlineGlobals<'_, 'ast, '_> {
    #[inline]
    fn is_blocked(&self, node: NodeId) -> bool {
        self.blocked_refs.contains(node)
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
                if root_id.is_some_and(|id| self.is_blocked(id)) {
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
                if self.typeof_idents.is_empty() || self.is_blocked(id.node_id()) {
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
                if root_id.is_some_and(|id| self.is_blocked(id)) {
                    return None;
                }
                self.typeof_chains.get(&chain).copied()
            }
            _ => None,
        }
    }

    fn visit_mut_member_target(&mut self, member: MemberExpression) {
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
    }

    /// Visits the receiver of a write or `delete` target without replacing
    /// static identifier/member chains that serve as the mutation target.
    fn visit_mut_target_expr(&mut self, expr: Expr) -> Option<Expr> {
        match self.ast.expr_data(expr) {
            ExprData::IdentifierReference(_) | ExprData::MetaProperty(_) => None,
            ExprData::MemberExpression(member) => {
                self.visit_mut_member_target(member);
                None
            }
            ExprData::ChainExpression(chain) => {
                let inner = chain.expression(self.ast);
                if let Some(new_inner) = self.visit_mut_target_expr(inner) {
                    chain.set_expression(self.ast, new_inner);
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

impl<'ast> VisitMut<'ast> for InlineGlobals<'_, 'ast, '_> {
    const VISIT_TS_TYPES: bool = false;
    fn ast(&mut self) -> &mut Ast<'ast> {
        self.ast
    }

    fn visit_mut_expr(&mut self, node: Expr) -> Option<Expr> {
        match self.ast.expr_data(node) {
            ExprData::IdentifierReference(id) => {
                if self.is_blocked(id.node_id()) {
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
            self.visit_mut_member_target(member);
            return None;
        }
        node.visit_mut_children_with(self)
    }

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

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::SourceType;
    use swc_next_ecma_codegen::{Options as CodegenOptions, generate};
    use swc_next_ecma_parser::{NoTokenParserConfig, Options as ParserOptions, Parser};

    use super::*;
    use crate::{Minifier, MinifierOptions};

    fn minify_with_define(
        source: &str,
        source_type: SourceType,
        entries: &[(&str, &str)],
        compress: bool,
    ) -> String {
        let allocator = Allocator::default();
        let parsed = Parser::init(
            &allocator,
            source,
            ParserOptions {
                source_type,
                preserve_parens: false,
                ..ParserOptions::default()
            },
            NoTokenParserConfig,
        )
        .parse();
        assert!(parsed.diagnostics.is_empty());
        let mut ast = parsed.ast;
        let define = Some(DefineOptions::new(entries.iter().copied()).unwrap());
        let options = MinifierOptions {
            define,
            compress: compress.then(Default::default),
            mangle: None,
        };
        Minifier::minify(&mut ast, options);
        generate(
            &ast,
            CodegenOptions {
                minify: true,
                ..CodegenOptions::default()
            },
        )
        .code
    }

    #[test]
    fn define_expressions_and_typeof() {
        let defs = &[
            ("__DEV__", "false"),
            ("CFG", "{ a: 1, b: [2] }"),
            ("SEQ", "1, 2"),
            ("MISSING", "undefined"),
            ("typeof window", "\"object\""),
            ("typeof process.env.NODE_ENV", "\"string\""),
            ("import.meta.env.MODE", "\"prod\""),
            ("typeof import.meta", "\"object\""),
            ("process.env", "{}"),
            ("process.env.NODE_ENV", "\"production\""),
        ];

        let out = minify_with_define("if (__DEV__) debug();", SourceType::Module, defs, true);
        assert_eq!(out, "");

        let out = minify_with_define("export const cfg = CFG;", SourceType::Module, defs, true);
        assert_eq!(out, "export const cfg={a:1,b:[2]};");

        let out = minify_with_define("foo(SEQ);", SourceType::Module, defs, true);
        assert_eq!(out, "foo(2);");

        let out = minify_with_define("export const u = MISSING;", SourceType::Module, defs, true);
        assert_eq!(out, "export const u=void 0;");

        let out = minify_with_define(
            "export const a = typeof window;",
            SourceType::Module,
            defs,
            true,
        );
        assert_eq!(out, "export const a=\"object\";");

        let out = minify_with_define(
            "export const b = typeof process.env.NODE_ENV;",
            SourceType::Module,
            defs,
            true,
        );
        assert_eq!(out, "export const b=\"string\";");

        let out = minify_with_define(
            "export const m = import.meta.env.MODE;",
            SourceType::Module,
            defs,
            true,
        );
        assert_eq!(out, "export const m=\"prod\";");

        let out = minify_with_define(
            "export const t = typeof import.meta;",
            SourceType::Module,
            defs,
            true,
        );
        assert_eq!(out, "export const t=\"object\";");

        let out = minify_with_define(
            "export const e = [process.env, process.env.NODE_ENV, process.env[\"NODE_ENV\"]];",
            SourceType::Module,
            defs,
            true,
        );
        assert_eq!(out, "export const e=[{},\"production\",\"production\"];");

        let out = minify_with_define(
            "export const x = { __DEV__ };",
            SourceType::Module,
            defs,
            false,
        );
        assert_eq!(out, "export const x={__DEV__:false};");
    }

    #[test]
    fn define_transitive_and_cyclic() {
        let defs = &[
            ("A", "B"),
            ("B", "1"),
            ("SELF", "SELF.b"),
            ("CYCLE_A", "CYCLE_B"),
            ("CYCLE_B", "CYCLE_A"),
        ];

        let out = minify_with_define("export const a = A;", SourceType::Module, defs, false);
        assert_eq!(out, "export const a=1;");

        let out = minify_with_define("export const b = SELF;", SourceType::Module, defs, false);
        assert_eq!(out, "export const b=SELF.b;");

        let out = minify_with_define("export const c = CYCLE_A;", SourceType::Module, defs, false);
        assert_eq!(out, "export const c=CYCLE_A;");
    }

    #[test]
    fn define_shadowing_and_validation() {
        let defs = &[("__DEV__", "true"), ("typeof window", "\"object\"")];

        let out = minify_with_define(
            "function f(window, __DEV__) { return [typeof window, __DEV__]; }",
            SourceType::Script,
            defs,
            false,
        );
        assert_eq!(
            out,
            "function f(window,__DEV__){return[typeof window,__DEV__]}"
        );

        let out = minify_with_define(
            "with (o) { use(__DEV__); }",
            SourceType::Script,
            defs,
            false,
        );
        assert_eq!(out, "with(o){use(__DEV__)}");

        let out = minify_with_define(
            "function f() { eval(''); return __DEV__; }",
            SourceType::Script,
            defs,
            false,
        );
        assert_eq!(out, "function f(){eval(\"\");return __DEV__}");

        let err = DefineOptions::new([("a + b", "1"), ("__DEV__", "const x = 1")]).unwrap_err();
        assert_eq!(err.len(), 2);

        let err = DefineOptions::new([("", "1")]).unwrap_err();
        assert_eq!(err.len(), 1);
    }
}
