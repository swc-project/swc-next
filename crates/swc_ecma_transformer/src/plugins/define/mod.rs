//! Match a read before descending into its operands. A replacement can
//! expose new expressions to the remaining hooks.
//!
//! `cargo run --example define`
//!
//! ```js
#![doc = include_str!("../../../examples/define/input.js")]
//! ```

mod template;

use std::collections::BTreeMap;
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{
    Ast, DUMMY_SP, Diagnostic, Expr, ExprData, GetSpan, NodeId, NodeKindData, PropertyKeyData,
    SetSpan, SourceType, UnaryOperator, Visit, VisitWith,
};
use swc_next_ecma_parser::{FragmentContext, NoTokenParserConfig, Options, Parser};
use swc_next_ecma_semantic::SymbolFlags;

use self::template::Template;
use crate::context::TransformCtx;

/// Follow the AST from the outermost member to its root. The usual failed
/// lookup only checks the last property, without allocating a path string.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
struct Keys {
    properties: NameMap<Keys>,
    identifiers: NameMap<usize>,
    import_meta: Option<usize>,
}

// Most source names miss. Check the byte length before comparing strings
// in the tree. Lengths sharing a bit still require an exact match.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
struct NameMap<T> {
    lengths: u64,
    entries: BTreeMap<String, T>,
}

impl<T: Default> NameMap<T> {
    fn length_bit(name: &str) -> u64 {
        1u64.wrapping_shl(name.len() as u32)
    }

    fn get_or_insert(&mut self, name: &str) -> &mut T {
        self.lengths |= Self::length_bit(name);
        self.entries.entry(name.to_owned()).or_default()
    }

    fn get(&self, name: &str) -> Option<&T> {
        if self.lengths & Self::length_bit(name) == 0 {
            return None;
        }
        self.entries.get(name)
    }
}

/// Substitutions for reads of globals, static paths (including `import.meta`)
/// and `typeof` expressions.
/// Local value bindings and mutation targets are left intact.
#[derive(Clone, Debug, Default, Eq, Hash, PartialEq)]
pub struct DefineOptions {
    reads: Keys,
    typeofs: Keys,
    values: Vec<String>,
    reserved: Vec<String>,
}

impl DefineOptions {
    /// Validate keys and parse replacement values as JavaScript expressions.
    /// Include quotes in the expression to substitute a string literal.
    /// Replacements can reference other keys. Expansion stops at a cycle.
    ///
    /// ```
    /// use swc_next_ecma_transformer::DefineOptions;
    ///
    /// let defines = DefineOptions::new([
    ///     ("__DEV__", "false"),
    ///     ("process.env.NODE_ENV", r#""production""#),
    /// ]).unwrap();
    /// assert!(!defines.is_empty());
    /// assert!(DefineOptions::new([("a + b", "1")]).is_err());
    /// ```
    pub fn new<K: AsRef<str>, V: Into<String>>(
        options: impl IntoIterator<Item = (K, V)>,
    ) -> Result<Self, Vec<Diagnostic>> {
        let mut defines = Self::default();
        let mut diagnostics = Vec::new();
        let allocator = Allocator::default();
        for (key, value) in options {
            let key = key.as_ref();
            let value = value.into();
            let source = Parser::init(&allocator, key, parser_options(), NoTokenParserConfig)
                .parse_expression_fragment(FragmentContext::TopLevel);
            let valid = source.is_ok_and(|source| {
                source.with(|ast| defines.insert(ast, ast.root_expression()).is_some())
            });
            if !valid {
                let mut diagnostic = Diagnostic::error("Invalid define key", DUMMY_SP);
                diagnostic.help = Some(format!("Expected a global name, static property path or typeof expression, got `{key}`").into());
                diagnostics.push(diagnostic);
            }
            let parsed = Parser::init(&allocator, &value, parser_options(), NoTokenParserConfig)
                .parse_expression_fragment(FragmentContext::TopLevel);
            if let Ok(parsed) = parsed {
                parsed.with(|ast| {
                    ast.root_expression().visit_with(&mut Names {
                        ast,
                        names: &mut defines.reserved,
                    });
                });
                defines.values.push(value);
            } else {
                let mut diagnostic = Diagnostic::error("Invalid define value", DUMMY_SP);
                diagnostic.help =
                    Some(format!("Expected a JavaScript expression for `{key}`").into());
                diagnostics.push(diagnostic);
            }
        }
        if diagnostics.is_empty() {
            Ok(defines)
        } else {
            Err(diagnostics)
        }
    }

    fn insert<B>(&mut self, ast: &Ast<'_, B>, expression: Expr<B>) -> Option<()> {
        let (typeof_, mut expr) = key(ast, expression);
        let mut keys = if typeof_ {
            &mut self.typeofs
        } else {
            &mut self.reads
        };
        let index = self.values.len();
        loop {
            match ast.expr_data(expr) {
                ExprData::ParenthesizedExpression(node) => expr = node.expression(ast),
                ExprData::MemberExpression(member) => {
                    let property = static_name(ast, member)?;
                    keys = keys.properties.get_or_insert(property);
                    expr = member.object(ast);
                }
                ExprData::IdentifierReference(id) => {
                    *keys.identifiers.get_or_insert(ast.get_utf8(id.name(ast))) = index;
                    return Some(());
                }
                ExprData::MetaProperty(meta)
                    if ast.get_utf8(meta.meta(ast).name(ast)) == "import" =>
                {
                    keys.import_meta = Some(index);
                    return Some(());
                }
                _ => return None,
            }
        }
    }

    fn lookup(
        &self,
        expression: Expr,
        typescript: bool,
        ctx: &TransformCtx<'_, '_>,
    ) -> Option<usize> {
        let ast = &*ctx.ast;
        let (typeof_, mut expr) = key(ast, expression);
        let mut keys = if typeof_ { &self.typeofs } else { &self.reads };
        loop {
            match ast.expr_data(expr) {
                ExprData::ParenthesizedExpression(node) => expr = node.expression(ast),
                ExprData::MemberExpression(member) => {
                    keys = keys.properties.get(static_name(ast, member)?)?;
                    expr = member.object(ast);
                }
                ExprData::IdentifierReference(id) => {
                    let &index = keys.identifiers.get(ast.get_utf8(id.name(ast)))?;
                    if let Some(symbol) = ctx.reference_symbol(id.node_id())
                        && !(typescript
                            && ctx
                                .semantic()
                                .symbol_flags(symbol)
                                .contains(SymbolFlags::AMBIENT))
                    {
                        return None;
                    }
                    return Some(index);
                }
                ExprData::MetaProperty(meta)
                    if ast.get_utf8(meta.meta(ast).name(ast)) == "import" =>
                {
                    return keys.import_meta;
                }
                _ => return None,
            }
        }
    }

    /// Returns `true` when no substitutions are configured.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

struct Names<'c, 'a, B> {
    ast: &'c Ast<'a, B>,
    names: &'c mut Vec<String>,
}

impl<'a, B> Visit<'a, B> for Names<'_, 'a, B> {
    fn ast(&self) -> &Ast<'a, B> {
        self.ast
    }

    fn enter_node(&mut self, node: NodeKindData<B>) {
        let name = match node {
            NodeKindData::BindingIdentifier(id) => id.name(self.ast),
            NodeKindData::IdentifierReference(id) => id.name(self.ast),
            _ => return,
        };
        self.names.push(self.ast.get_utf8(name).to_owned());
    }
}

pub(crate) struct Defines<'o> {
    options: &'o DefineOptions,
    templates: Vec<Option<Template>>,
    active: Vec<(usize, Option<NodeId>)>,
}

impl<'o> Defines<'o> {
    pub(crate) fn new(options: &'o DefineOptions, ctx: &mut TransformCtx<'_, '_>) -> Self {
        for name in &options.reserved {
            ctx.reserve_name(name);
        }
        let templates = std::iter::repeat_with(|| None)
            .take(options.values.len())
            .collect();
        Self {
            options,
            templates,
            active: Vec::new(),
        }
    }

    pub(crate) fn enter_expr(
        &mut self,
        node: Expr,
        typescript: bool,
        ctx: &mut TransformCtx<'_, '_>,
    ) -> Option<Expr> {
        let index = self.options.lookup(node, typescript, ctx)?;
        if self.active.iter().any(|&(key, _)| key == index) || mutation_target(node, ctx) {
            return None;
        }
        let parent = ctx.parent();
        if let Some(NodeKindData::ObjectProperty(prop)) = parent.map(|id| ctx.ast.kind_data(id))
            && prop.value(ctx.ast) == node
        {
            prop.set_shorthand(ctx.ast, false);
        }
        if self.templates[index].is_none() {
            self.templates[index] = Template::parse(&self.options.values[index], ctx);
        }
        let value = self.templates[index].as_ref()?.instantiate(ctx);
        value.set_span(ctx.ast, node.span(ctx.ast));
        self.active.push((index, parent));
        Some(ctx.inherits_comments(value, node))
    }

    // ReplaceContinue enters a new root in the same slot. A chain of
    // definitions remains active until that slot finishes, including all
    // nested expansions, so self-referential definitions terminate.
    pub(crate) fn exit_expr(&mut self, parent: Option<NodeId>) {
        while self
            .active
            .last()
            .is_some_and(|&(_, owner)| owner == parent)
        {
            self.active.pop();
        }
    }
}

fn parser_options() -> Options {
    Options {
        source_type: SourceType::Module,
        ..Options::default()
    }
}

fn key<B>(ast: &Ast<'_, B>, mut expr: Expr<B>) -> (bool, Expr<B>) {
    while let Some(paren) = expr.as_parenthesized_expression(ast) {
        expr = paren.expression(ast);
    }
    if let Some(unary) = expr.as_unary_expression(ast)
        && unary.operator(ast) == UnaryOperator::Typeof
    {
        return (true, unary.argument(ast));
    }
    (false, expr)
}

fn static_name<'a, B>(
    ast: &Ast<'a, B>,
    member: swc_next_ecma_ast::MemberExpression<B>,
) -> Option<&'a str> {
    if member.optional(ast) {
        return None;
    }
    match ast.property_key_data(member.property(ast)) {
        PropertyKeyData::IdentifierName(id) => Some(ast.get_utf8(id.name(ast))),
        PropertyKeyData::Expr(expr) => ast
            .get_wtf8(expr.as_string_literal(ast)?.value(ast))
            .as_str(),
    }
}

fn mutation_target(node: Expr, ctx: &TransformCtx<'_, '_>) -> bool {
    let ast = &*ctx.ast;
    let mut child = node.node_id();
    for parent in ctx.ancestors().skip(1) {
        match ast.kind_data(parent) {
            NodeKindData::MemberExpression(member) if member.object(ast).node_id() == child => {}
            NodeKindData::ParenthesizedExpression(_) | NodeKindData::ChainExpression(_) => {}
            NodeKindData::UnaryExpression(unary) => {
                return unary.operator(ast) == UnaryOperator::Delete;
            }
            NodeKindData::AssignmentExpression(assign) => {
                return assign.left(ast).node_id() == child;
            }
            NodeKindData::ForOfStatement(stmt) => return stmt.left(ast).node_id() == child,
            NodeKindData::ForInStatement(stmt) => return stmt.left(ast).node_id() == child,
            NodeKindData::BindingProperty(prop) => return prop.value(ast).node_id() == child,
            NodeKindData::AssignmentPattern(pattern) => {
                return pattern.left(ast).node_id() == child;
            }
            NodeKindData::UpdateExpression(_)
            | NodeKindData::ArrayPattern(_)
            | NodeKindData::BindingRestElement(_) => return true,
            _ => return false,
        }
        child = parent;
    }
    false
}
