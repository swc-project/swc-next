//! Translate the live plugin tree, not its source (earlier plugins may have edited it).
use babel::common::{BaseNode, Comment, CommentData, Position, SourceLocation};
use n::{AstNode, GetSpan};
use react_compiler_ast as babel;
use swc_next_ecma_ast as n;
mod b {
    pub use react_compiler_ast::{
        common::RawNode, declarations::*, expressions::*, jsx::*, literals::*, operators::*,
        patterns::*, statements::*,
    };
}

mod forward;
mod reverse;

type Result<T> = std::result::Result<T, &'static str>;

pub(super) struct Context<'s, 'a> {
    ast: &'s mut n::Ast<'a>,
    input_nodes: usize,
    lines: Vec<u32>,
    typed_nodes: rustc_hash::FxHashMap<(u8, u32, u32), n::NodeId>,
    binding_types: rustc_hash::FxHashMap<n::Span, Option<n::TsTypeAnnotation>>,
    spread_children: rustc_hash::FxHashMap<(u32, u32), n::Span>,
    callee_wrappers: std::cell::RefCell<rustc_hash::FxHashMap<u32, Vec<n::Expr>>>,
    non_ascii: Vec<(u32, u32)>,
}

impl<'s, 'a> Context<'s, 'a> {
    pub(super) fn new(ast: &'s mut n::Ast<'a>) -> Self {
        let source = ast.source();
        let mut lines = vec![0u32];
        let mut chars = source.char_indices().peekable();
        while let Some((_, ch)) = chars.next() {
            if ch == '\r' {
                if matches!(chars.peek(), Some(&(_, '\n'))) {
                    chars.next();
                }
                lines.push(chars.peek().map_or(source.len() as u32, |&(i, _)| i as u32));
            } else if matches!(ch, '\n' | '\u{2028}' | '\u{2029}') {
                lines.push(chars.peek().map_or(source.len() as u32, |&(i, _)| i as u32));
            }
        }
        let mut non_ascii = Vec::new();
        let mut adjust = 0u32;
        for (offset, ch) in source.char_indices() {
            if !ch.is_ascii() {
                let bytes = ch.len_utf8() as u32;
                let units = ch.len_utf16() as u32;
                let diff = bytes - units;
                if diff > 0 {
                    adjust += diff;
                    non_ascii.push((offset as u32 + bytes, adjust));
                }
            }
        }
        let mut typed_nodes = rustc_hash::FxHashMap::default();
        let mut binding_types = rustc_hash::FxHashMap::default();
        let mut spread_children = rustc_hash::FxHashMap::default();
        for (id, &kind) in ast.node_kinds().iter_enumerated() {
            if kind == n::NodeKind::JsxSpreadChild {
                let n::NodeKindData::JsxSpreadChild(d) = ast.kind_data(id) else {
                    unreachable!()
                };
                let child = d.span(ast);
                if !child.is_dummy() {
                    let mut expr = d.expression(ast);
                    loop {
                        let expr_span = expr.span(ast);
                        if !expr_span.is_dummy() {
                            spread_children
                                .entry((expr_span.start, expr_span.end))
                                .or_insert(child);
                        }
                        expr = match ast.expr_data(expr) {
                            n::ExprData::ParenthesizedExpression(v) => v.expression(ast),
                            n::ExprData::ChainExpression(v) => v.expression(ast),
                            n::ExprData::TsAsExpression(v) => v.expression(ast),
                            n::ExprData::TsSatisfiesExpression(v) => v.expression(ast),
                            n::ExprData::TsTypeAssertion(v) => v.expression(ast),
                            n::ExprData::TsNonNullExpression(v) => v.expression(ast),
                            n::ExprData::TsInstantiationExpression(v) => v.expression(ast),
                            _ => break,
                        };
                    }
                }
            }
        }
        if ast.is_ts() {
            for (id, &kind) in ast.node_kinds().iter_enumerated() {
                let keep = match kind {
                    n::NodeKind::Function | n::NodeKind::ArrowFunctionExpression => true,
                    n::NodeKind::CallExpression
                    | n::NodeKind::NewExpression
                    | n::NodeKind::JsxOpeningElement
                    | n::NodeKind::TaggedTemplateExpression => match ast.kind_data(id) {
                        n::NodeKindData::CallExpression(v) => v.type_arguments(ast).is_some(),
                        n::NodeKindData::NewExpression(v) => v.type_arguments(ast).is_some(),
                        n::NodeKindData::JsxOpeningElement(v) => v.type_arguments(ast).is_some(),
                        n::NodeKindData::TaggedTemplateExpression(v) => {
                            v.type_arguments(ast).is_some()
                        }
                        _ => unreachable!(),
                    },
                    _ => false,
                };
                if keep {
                    let span = ast.span(id);
                    if !span.is_dummy() {
                        typed_nodes.insert((kind as u8, span.start, span.end), id);
                    }
                }
                if kind == n::NodeKind::VariableDeclarator {
                    let n::NodeKindData::VariableDeclarator(d) = ast.kind_data(id) else {
                        unreachable!()
                    };
                    // React retains the binding span even when it splits a declaration
                    // or emits a standalone `let`. Earlier plugins can duplicate spans.
                    let span = d.id(ast).span(ast);
                    if !span.is_dummy() {
                        binding_types
                            .entry(span)
                            .and_modify(|ty| *ty = None)
                            .or_insert(d.type_annotation(ast));
                    }
                }
            }
        }
        Self {
            input_nodes: ast.node_count(),
            ast,
            lines,
            typed_nodes,
            binding_types,
            spread_children,
            callee_wrappers: std::cell::RefCell::default(),
            non_ascii,
        }
    }
    pub(super) fn has_binding_name(&self, name: &str) -> bool {
        has_binding_name(self.ast, name)
    }
    fn loc(&self, span: n::Span) -> SourceLocation {
        let position = |index| {
            let line = self.lines.partition_point(|&start| start <= index);
            let line_start = self.lines[line - 1];
            let adjust = |position: u32| {
                let count = self.non_ascii.partition_point(|&(end, _)| end <= position);
                if count == 0 {
                    0
                } else {
                    self.non_ascii[count - 1].1
                }
            };
            Position {
                line: line as u32,
                column: (index - line_start) - (adjust(index) - adjust(line_start)),
                index: Some(index),
            }
        };
        SourceLocation {
            start: position(span.start),
            end: position(span.end),
            filename: None,
            identifier_name: None,
        }
    }
    fn base(&self, node: impl AstNode) -> BaseNode {
        let id = node.node_id();
        let span = self.ast.span(id);
        BaseNode {
            start: Some(span.start),
            end: Some(span.end),
            node_id: Some(id.raw()),
            loc: Some(self.loc(span)),
            ..Default::default()
        }
    }
    fn original(&self, base: &BaseNode) -> Option<n::NodeKindData> {
        let id = base.node_id?;
        ((id as usize) < self.input_nodes).then(|| self.ast.kind_data(id.into()))
    }
    fn typed_node(&self, base: &BaseNode, kind: n::NodeKind) -> Option<n::NodeKindData> {
        self.original(base)
            .filter(|n| self.ast.node_kind(n.node_id()) == kind)
            .or_else(|| {
                let s = span(base);
                self.typed_nodes
                    .get(&(kind as u8, s.start, s.end))
                    .map(|&id| self.ast.kind_data(id))
            })
    }
    pub(super) fn file(&self) -> Result<babel::File> {
        let root = self.ast.root_program();
        let base = self.base(root);
        let comments = self
            .ast
            .comments()
            .iter()
            .filter_map(|c| {
                let data = CommentData {
                    value: c.text(self.ast.source())?.into(),
                    start: Some(c.span.start),
                    end: Some(c.span.end),
                    loc: Some(self.loc(c.span)),
                };
                Some(match c.kind {
                    n::CommentKind::Block => Comment::CommentBlock(data),
                    n::CommentKind::Line => Comment::CommentLine(data),
                })
            })
            .collect();
        Ok(babel::File {
            base: base.clone(),
            program: babel::Program {
                base,
                body: self.read_stmt_list(root.body(self.ast))?,
                directives: self.read_directive_list(root.directives(self.ast))?,
                source_type: if self.ast.is_module() {
                    babel::SourceType::Module
                } else {
                    babel::SourceType::Script
                },
                interpreter: root
                    .hashbang(self.ast)
                    .map(|h| babel::InterpreterDirective {
                        base: self.base(h),
                        value: self.ast.get_utf8(h.value(self.ast)).into(),
                    }),
                source_file: None,
            },
            comments,
            errors: Vec::new(),
        })
    }
    pub(super) fn replace(&mut self, file: &babel::File) -> Result<()> {
        let root = self.ast.root_program();
        let extra_data = self.ast.extra_data_count();
        let lists = (|| {
            Ok((
                self.write_directive_list(&file.program.directives)?,
                self.write_stmt_list(&file.program.body)?,
            ))
        })();
        let (directives, body) = match lists {
            Ok(lists) => lists,
            Err(error) => {
                // SAFETY: conversion only appends nodes/lists. The input root
                // and all its reachable fields are unchanged until both lists exist.
                unsafe { self.ast.truncate(self.input_nodes, extra_data) };
                return Err(error);
            }
        };
        root.set_directives(self.ast, directives);
        root.set_body(self.ast, body);
        Ok(())
    }
}

pub(super) fn has_binding_name(ast: &n::Ast, name: &str) -> bool {
    ast.node_kinds().iter_enumerated().any(|(id, &kind)| {
        kind == n::NodeKind::BindingIdentifier
            && matches!(
                ast.kind_data(id),
                n::NodeKindData::BindingIdentifier(b)
                    if ast.get_utf8(b.name(ast)) == name
            )
    })
}

fn span(base: &BaseNode) -> n::Span {
    match (base.start, base.end) {
        (Some(start), Some(end)) => n::Span::new(start, end),
        _ => base
            .loc
            .as_ref()
            .and_then(|l| Some(n::Span::new(l.start.index?, l.end.index?)))
            .unwrap_or(n::DUMMY_SP),
    }
}

fn decoded<'a>(value: &'a str, raw: Option<&str>) -> std::borrow::Cow<'a, str> {
    // Next can keep source lexemes or decode entities while parsing. Avoid
    // decoding twice (e.g. &amp;amp;) in the latter case.
    if raw.is_some_and(|raw| {
        raw != value
            && n::jsx::decode_jsx_entities_wtf8(raw)
                .and_then(|decoded| decoded.as_str().map(str::to_owned))
                .as_deref()
                == Some(value)
    }) {
        return value.into();
    }
    if let Some(decoded) = n::jsx::decode_jsx_entities_wtf8(value)
        && let Some(text) = decoded.as_str()
    {
        return std::borrow::Cow::Owned(text.to_owned());
    }
    n::jsx::decode_jsx_entities_utf8(value).map_or_else(|| value.into(), Into::into)
}

fn checked_expr(id: n::NodeId, c: &Context) -> Result<n::Expr> {
    if !c.ast.node_kind(id).is_expr() {
        return Err("incompatible compiler AST field");
    }
    // SAFETY: the id is from this context and the concrete kind belongs to Expr.
    Ok(unsafe { n::Expr::from_node_id_unchecked(id) })
}

fn checked_stmt(id: n::NodeId, c: &Context) -> Result<n::Stmt> {
    if !c.ast.node_kind(id).is_stmt() {
        return Err("incompatible compiler AST field");
    }
    // SAFETY: the id is from this context and the concrete kind belongs to Stmt.
    Ok(unsafe { n::Stmt::from_node_id_unchecked(id) })
}

fn checked_binding_pattern(id: n::NodeId, c: &Context) -> Result<n::BindingPattern> {
    if !c.ast.node_kind(id).is_binding_pattern() {
        return Err("incompatible compiler AST field");
    }
    // SAFETY: the id is from this context and the concrete kind belongs to BindingPattern.
    Ok(unsafe { n::BindingPattern::from_node_id_unchecked(id) })
}

fn checked_assignment_target(id: n::NodeId, c: &Context) -> Result<n::AssignmentTarget> {
    if !c.ast.node_kind(id).is_assignment_target() {
        return Err("incompatible compiler AST field");
    }
    // SAFETY: the id is from this context and the concrete kind belongs to AssignmentTarget.
    Ok(unsafe { n::AssignmentTarget::from_node_id_unchecked(id) })
}

fn checked_simple_assignment_target(
    id: n::NodeId,
    c: &Context,
) -> Result<n::SimpleAssignmentTarget> {
    if !c.ast.node_kind(id).is_simple_assignment_target() {
        return Err("incompatible compiler AST field");
    }
    // SAFETY: the id is from this context and the concrete kind belongs to SimpleAssignmentTarget.
    Ok(unsafe { n::SimpleAssignmentTarget::from_node_id_unchecked(id) })
}

fn checked_formal_parameter_pattern(
    id: n::NodeId,
    c: &Context,
) -> Result<n::FormalParameterPattern> {
    if !c.ast.node_kind(id).is_formal_parameter_pattern() {
        return Err("incompatible compiler AST field");
    }
    // SAFETY: the id is from this context and the concrete kind belongs to FormalParameterPattern.
    Ok(unsafe { n::FormalParameterPattern::from_node_id_unchecked(id) })
}

fn checked_ts_type(id: n::NodeId, c: &Context) -> Result<n::TsType> {
    if !c.ast.node_kind(id).is_ts_type() {
        return Err("incompatible compiler AST field");
    }
    // SAFETY: the id is from this context and the concrete kind belongs to TsType.
    Ok(unsafe { n::TsType::from_node_id_unchecked(id) })
}
