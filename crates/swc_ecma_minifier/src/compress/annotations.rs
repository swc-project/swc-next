//! Comment annotation helpers (`/* #__PURE__ */`, `/* #__NOINLINE__ */`,
//! `/* #__NO_SIDE_EFFECTS__ */`) shared across compression passes.
//!
//! Recognizes no-inline annotations, attaches `/* #__PURE__ */` annotations to
//! their calls so they stay attached when calls move, and removes stale
//! annotations whose annotated calls were eliminated.
//!
//! ```js
//! // Before
//! function f() {
//!   const a = /* #__PURE__ */ make();
//!   return use(a);
//! }
//!
//! // After
//! function f() {
//!   return use(/* #__PURE__ */ make());
//! }
//! ```

use rustc_hash::{FxHashMap, FxHashSet};
use swc_next_allocator::vec::ArenaVec;
use swc_next_ecma_ast::{Ast, Comment, CommentKind, ExprData, NodeId, NodeKindData, Span, Visit};

/// The annotations that mark a call as pure, as the code generator
/// recognizes them.
pub(super) const PURE_ANNOTATIONS: [&[u8]; 4] = [
    b"@__PURE__",
    b"#__PURE__",
    b"@__NO_SIDE_EFFECTS__",
    b"#__NO_SIDE_EFFECTS__",
];

/// Whether a `/*@__NOINLINE__*/` or `/*#__NOINLINE__*/` comment comes
/// right before `span`, the span of a call, also before parentheses that
/// hold only the call, as in `/* #__NOINLINE__ */ (f())`.
pub(super) fn noinline(ast: &Ast<'_>, span: Span) -> bool {
    annotated_expression(ast, span, &[b"@__NOINLINE__", b"#__NOINLINE__"])
}

/// Bind each PURE comment to its original invocation before any pass can move
/// or discard it. Keep the original comments during compression: inlining and
/// collapsing consult them to avoid moving annotated source. The caller installs
/// the filtered comment list afterwards so only surviving node flags are printed.
pub(super) fn bind_pure_annotations<'a>(ast: &mut Ast<'a>) -> Option<ArenaVec<'a, Comment>> {
    let source = ast.source();
    let is_pure = |c: &Comment| {
        c.kind == CommentKind::Block
            && matches!(
                c.text(source).map(str::trim_ascii),
                Some("#__PURE__" | "@__PURE__")
            )
    };
    if !ast.comments().iter().any(is_pure) {
        return None;
    }
    let mut calls = PureCandidates {
        ast,
        candidates: FxHashMap::default(),
        chained: FxHashSet::default(),
    };
    calls.visit_program(ast.root_program());
    let mut retained = ArenaVec::new_in(ast.allocator());
    let mut marked = Vec::new();
    let mut next_token = 0;
    for &comment in ast.comments() {
        if !is_pure(&comment) {
            retained.push(comment);
        } else if comment.span.end as usize > next_token {
            // Consecutive annotations before the same token have one owner.
            let rest = skip_trivia(&source[comment.span.end as usize..]);
            next_token = source.len() - rest.len();
            if let Some(id) = calls.target(source, rest) {
                marked.push(id);
            }
        }
    }
    for id in marked {
        match ast.kind_data(id) {
            NodeKindData::CallExpression(call) => call.set_pure(ast, true),
            NodeKindData::NewExpression(new) => new.set_pure(ast, true),
            NodeKindData::TaggedTemplateExpression(tagged) => tagged.set_pure(ast, true),
            _ => unreachable!(),
        }
    }
    Some(retained)
}

/// The outermost invocation at each starting offset, in tree rather than arena order.
struct PureCandidates<'a, 'b> {
    ast: &'b Ast<'a>,
    candidates: FxHashMap<u32, NodeId>,
    chained: FxHashSet<NodeId>,
}

impl PureCandidates<'_, '_> {
    fn target(&self, source: &str, mut rest: &str) -> Option<NodeId> {
        let mut parens = 0;
        loop {
            let offset = (source.len() - rest.len()) as u32;
            if let Some(&id) = self.candidates.get(&offset) {
                // The parser can strip parentheses. Only look through them if
                // they wrap this invocation, not a sequence that begins with it.
                let mut tail = source.get(self.ast.span(id).end as usize..)?;
                for _ in 0..parens {
                    tail = skip_trivia(tail).strip_prefix(')')?;
                }
                return Some(id);
            }
            rest = skip_trivia(rest.strip_prefix('(')?);
            parens += 1;
        }
    }
}

fn skip_trivia(mut s: &str) -> &str {
    loop {
        s = s.trim_start_matches(|c: char| c.is_whitespace() || c == '\u{feff}');
        if let Some(comment) = s.strip_prefix("/*") {
            s = comment.split_once("*/").map_or("", |(_, rest)| rest);
        } else if let Some(comment) = s.strip_prefix("//") {
            s = comment
                .find(['\r', '\n', '\u{2028}', '\u{2029}'])
                .map_or("", |i| &comment[i..]);
        } else {
            return s;
        }
    }
}

impl<'a> Visit<'a> for PureCandidates<'a, '_> {
    const VISIT_TS_TYPES: bool = false;

    fn ast(&self) -> &Ast<'a> {
        self.ast
    }

    fn enter_node(&mut self, node: NodeKindData) {
        let ast = self.ast;
        match node {
            NodeKindData::ChainExpression(chain) => {
                // Parenthesizing a call in the middle of a chain would end it.
                let mut expr = chain.expression(ast);
                loop {
                    expr = match ast.expr_data(expr) {
                        ExprData::MemberExpression(member) => member.object(ast),
                        ExprData::CallExpression(call) => call.callee(ast),
                        _ => break,
                    };
                    if let ExprData::CallExpression(call) = ast.expr_data(expr) {
                        self.chained.insert(call.node_id());
                    }
                }
                return;
            }
            NodeKindData::CallExpression(call) if !self.chained.contains(&call.node_id()) => {}
            NodeKindData::TaggedTemplateExpression(_) | NodeKindData::NewExpression(_) => {}
            _ => return,
        }
        let id = node.node_id();
        self.candidates.entry(ast.span(id).start).or_insert(id);
    }
}

/// Whether a `/* @__PURE__ */` or `/* #__PURE__ */` annotation comes right
/// before `span`, the span of a call or a `new` expression, also before
/// parentheses that hold only the expression, as in `/* #__PURE__ */ (f())`,
/// as terser and the code generator recognize it.
pub(super) fn pure_annotation(ast: &Ast<'_>, span: Span) -> bool {
    annotated_expression(ast, span, &[b"@__PURE__", b"#__PURE__"])
}

fn annotated_expression(ast: &Ast<'_>, span: Span, annotations: &[&[u8]]) -> bool {
    if ast.comments().is_empty() {
        return false;
    }
    if annotated_before(ast, span.start, annotations) {
        return true;
    }
    let source = ast.source().as_bytes();
    // In `/* #__PURE__ */ (f(), g)()`, the annotation is for the outer call.
    let closed = source[span.end as usize..]
        .iter()
        .find(|byte| !byte.is_ascii_whitespace())
        == Some(&b')');
    if !closed {
        return false;
    }
    let before = source[..span.start as usize]
        .iter()
        .rposition(|byte| *byte != b'(' && !byte.is_ascii_whitespace())
        .map_or(0, |index| index as u32 + 1);
    before < span.start && annotated_before(ast, before, annotations)
}

/// Whether a block comment with one of `annotations` comes right before
/// `start`, with only whitespace and other comments between them.
pub(super) fn annotated_before(ast: &Ast<'_>, start: u32, annotations: &[&[u8]]) -> bool {
    let comments = ast.comments();
    if comments.is_empty() {
        return false;
    }
    let before = comments.partition_point(|comment| comment.span.end <= start);
    annotated_before_in(ast, &comments[..before], start, annotations)
}

fn annotated_before_in(
    ast: &Ast<'_>,
    comments: &[swc_next_ecma_ast::Comment],
    start: u32,
    annotations: &[&[u8]],
) -> bool {
    if comments.is_empty() {
        return false;
    }
    let source = ast.source().as_bytes();
    let mut end = start;
    for comment in comments.iter().rev() {
        if !source[comment.span.end as usize..end as usize]
            .iter()
            .all(u8::is_ascii_whitespace)
        {
            return false;
        }
        let value = ast.get_utf8(comment.value(source));
        if comment.kind == CommentKind::Block
            && annotations.contains(&value.as_bytes().trim_ascii())
        {
            return true;
        }
        end = comment.span.start;
    }
    false
}

/// Whether a comment falls inside `span`, or a pure annotation falls right
/// before `start`.
pub(super) fn has_comments(ast: &Ast<'_>, span: Span, start: u32) -> bool {
    let comments = ast.comments();
    if comments.is_empty() {
        return false;
    }
    let first = comments.partition_point(|comment| comment.span.start < span.start);
    if let Some(comment) = comments.get(first) {
        if comment.span.end <= span.end {
            return true;
        }
        if start > span.start || comment.span.end <= start {
            return annotated_before(ast, start, &PURE_ANNOTATIONS);
        }
    } else if start > span.start {
        return annotated_before(ast, start, &PURE_ANNOTATIONS);
    }
    if first == 0 {
        return false;
    }
    let before = if comments[first - 1].span.end <= start {
        first
    } else {
        comments[..first].partition_point(|comment| comment.span.end <= start)
    };
    annotated_before_in(ast, &comments[..before], start, &PURE_ANNOTATIONS)
}

/// Whether a `/* #__PURE__ */` or `/* #__NO_SIDE_EFFECTS__ */` annotation
/// is in `span`, as the code generator recognizes it.
pub(super) fn has_annotation(ast: &Ast<'_>, span: Span) -> bool {
    let comments = ast.comments();
    if comments.is_empty() {
        return false;
    }
    let first = comments.partition_point(|comment| comment.span.start < span.start);
    comments[first..]
        .iter()
        .take_while(|comment| comment.span.end <= span.end)
        .any(|comment| {
            comment.kind == CommentKind::Block
                && PURE_ANNOTATIONS.contains(
                    &ast.get_utf8(comment.value(ast.source().as_bytes()))
                        .as_bytes()
                        .trim_ascii(),
                )
        })
}
