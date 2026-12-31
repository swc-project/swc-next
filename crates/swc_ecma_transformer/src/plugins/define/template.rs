//! Cache used replacements per file. A value can contain functions and
//! classes. Bind those scopes in the small template, then map them onto every
//! clone. Free names resolve at the insertion site.
use swc_next_allocator::Allocator;
use swc_next_ecma_ast::{
    Ast, CloneIn, CloneInto, Expr, NodeId, NodeKind, NodeKindData, ScopeId, SymbolId, Visit,
    VisitWith,
};
use swc_next_ecma_parser::{NoTokenParserConfig, Parser};
use swc_next_ecma_semantic::{
    ReferenceFlags, SymbolFlags, analyze,
    scope::{ScopeFlags, ScopeKind},
};

use crate::{context::TransformCtx, normalize::Normalizer};

pub(super) struct Template {
    expression: Expr,
    bindings: Option<Box<Bindings>>,
}

struct Bindings {
    scopes: Vec<Option<(usize, ScopeId, ScopeKind, ScopeFlags)>>,
    symbols: usize,
    declarations: Vec<(usize, ScopeId, SymbolId, SymbolFlags)>,
    references: Vec<(usize, ScopeId, Option<SymbolId>, ReferenceFlags)>,
}

impl Template {
    pub(super) fn parse(value: &str, ctx: &mut TransformCtx<'_, '_>) -> Option<Self> {
        // Parentheses put object and function literals in expression position.
        // Require the entire value to parse as one parenthesized expression.
        let source = format!("({value}\n)");
        let allocator = Allocator::default();
        let output = Parser::init(
            &allocator,
            &source,
            super::parser_options(),
            NoTokenParserConfig,
        )
        .parse();
        if !output.diagnostics.is_empty() {
            return None;
        }
        let mut parsed = output.ast;
        let root = parsed.root_program();
        // SAFETY: All handles below come from the parsed template. Only the
        // destination clone and ordinal positions survive the temporary AST.
        let ast = unsafe { parsed.ast() };
        let body = root.body(ast);
        if body.len() != 1 {
            return None;
        }
        let stmt = ast
            .get_node_in_sub_range(body.iter().next()?)
            .as_expression_statement(ast)?;
        stmt.expression(ast).as_parenthesized_expression(ast)?;
        Normalizer::normalize_runtime(&mut parsed);
        // SAFETY: Normalization retained the expression statement owner.
        let ast = unsafe { parsed.ast() };
        let source = stmt.expression(ast);
        let expression = source.clone_into_ast(ast, ctx.ast);
        if !ast.node_kinds().iter().any(|kind| {
            matches!(
                kind,
                NodeKind::IdentifierReference
                    | NodeKind::Function
                    | NodeKind::Class
                    | NodeKind::ArrowFunctionExpression
            )
        }) {
            return Some(Self {
                expression,
                bindings: None,
            });
        }

        let analyzed = analyze(&parsed, Default::default());
        let semantic = analyzed.semantic.semantic();
        let mut ordinals = vec![0; ast.node_count()];
        for (index, node) in nodes(source, ast).into_iter().enumerate() {
            ordinals[node.index()] = index;
        }
        let scopes = semantic
            .scopes()
            .iter()
            .map(|scope| {
                if matches!(scope.kind, ScopeKind::Global | ScopeKind::Module) {
                    return None;
                }
                Some((
                    ordinals[scope.node.index()],
                    scope.parent?,
                    scope.kind,
                    scope.flags,
                ))
            })
            .collect();
        let declarations = semantic
            .iter_declarations()
            .filter_map(|entry| {
                let decl = entry.declaration;
                let NodeKindData::BindingIdentifier(_) = ast.kind_data(decl.node) else {
                    return None;
                };

                Some((
                    ordinals[decl.node.index()],
                    decl.scope,
                    decl.symbol,
                    decl.flags,
                ))
            })
            .collect();
        let references = semantic
            .iter_references()
            .filter_map(|entry| {
                let reference = entry.reference;
                let NodeKindData::IdentifierReference(_) = ast.kind_data(reference.node) else {
                    return None;
                };

                Some((
                    ordinals[reference.node.index()],
                    reference.scope,
                    reference.symbol,
                    reference.flags,
                ))
            })
            .collect();
        let bindings = Bindings {
            scopes,
            symbols: semantic.symbol_count(),
            declarations,
            references,
        };
        Some(Self {
            expression,
            bindings: Some(Box::new(bindings)),
        })
    }

    pub(super) fn instantiate(&self, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        let expr = self.expression.clone_in(ctx.ast);
        ctx.index_allocations();
        let Some(plan) = &self.bindings else {
            return expr;
        };
        let nodes = nodes(expr, ctx.ast);
        let outer = ctx.current_scope();
        let mut scopes = Vec::with_capacity(plan.scopes.len());
        for &scope in &plan.scopes {
            let scope = match scope {
                None => outer,
                Some((ordinal, parent, kind, flags)) => {
                    ctx.create_child_scope(scopes[parent.index()], nodes[ordinal], kind, flags)
                }
            };
            scopes.push(scope);
        }
        let mut symbols = vec![None; plan.symbols];
        for &(index, scope, symbol, flags) in &plan.declarations {
            let NodeKindData::BindingIdentifier(id) = ctx.ast.kind_data(nodes[index]) else {
                unreachable!()
            };
            symbols[symbol.index()] = Some(ctx.register_binding(scopes[scope.index()], id, flags));
        }
        for &(index, scope, symbol, flags) in &plan.references {
            let NodeKindData::IdentifierReference(id) = ctx.ast.kind_data(nodes[index]) else {
                unreachable!()
            };
            let scope = scopes[scope.index()];
            let target = symbol.and_then(|id| symbols[id.index()]).or_else(|| {
                let name = ctx.ast.get_utf8(id.name(ctx.ast));
                ctx.typescript()
                    .lookup_value(ctx.semantic(), outer, name.as_bytes())
            });
            ctx.register_reference(scope, id, target, flags);
        }
        expr
    }
}

// CloneInto and CloneIn can allocate children in different orders. Match
// semantic entries by structural order, independent of arena allocation.
fn nodes(expr: Expr, ast: &Ast<'_>) -> Vec<NodeId> {
    struct Nodes<'c, 'a> {
        ast: &'c Ast<'a>,
        nodes: Vec<NodeId>,
    }
    impl<'a> Visit<'a> for Nodes<'_, 'a> {
        fn ast(&self) -> &Ast<'a> {
            self.ast
        }
        fn enter_node(&mut self, node: NodeKindData) {
            self.nodes.push(node.node_id());
        }
    }
    let mut visitor = Nodes {
        ast,
        nodes: Vec::new(),
    };
    expr.visit_with(&mut visitor);
    visitor.nodes
}
