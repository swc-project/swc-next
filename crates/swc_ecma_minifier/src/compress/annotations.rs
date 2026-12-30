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

use rustc_hash::FxHashMap;
use swc_next_allocator::vec::ArenaVec;
use swc_next_ecma_ast::{
    Ast, Comment, ExprData, NodeId, NodeKind, NodeKindData, NodeVisitor, Span, WalkAction,
    WalkFilter,
};

use crate::id_set::IdSet;

#[inline]
fn is_pure_or_no_side_effects(comment: &Comment, source: &str) -> bool {
    comment.is_pure(source) || comment.is_no_side_effects(source)
}

/// Whether a `/*@__NOINLINE__*/`, `/*#__NOINLINE__*/`, or `// #__NOINLINE__`
/// comment comes right before `span`, the span of a call, also before
/// parentheses that hold only the call, as in `/* #__NOINLINE__ */ (f())`.
pub(super) fn noinline(ast: &Ast<'_>, span: Span) -> bool {
    annotated_expression(ast, span, Comment::is_noinline)
}

/// Bind each PURE comment to its original invocation before any pass can move
/// or discard it. Keep the original comments during compression: inlining and
/// collapsing consult them to avoid moving annotated source. The caller installs
/// the filtered comment list afterwards so only surviving node flags are printed.
pub(super) fn bind_pure_annotations<'a>(ast: &mut Ast<'a>) -> Option<ArenaVec<'a, Comment>> {
    let source = ast.source();
    let is_pure = |comment: &Comment| comment.is_pure(source);
    if !ast.comments().iter().any(is_pure) {
        return None;
    }
    let mut calls = PureCandidates {
        ast,
        candidates: FxHashMap::default(),
        chained: IdSet::default(),
    };
    ast.walk(
        ast.root_program().node_id(),
        &PureCandidates::FILTER,
        &mut calls,
    );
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
    chained: IdSet<NodeId>,
}

impl PureCandidates<'_, '_> {
    const FILTER: WalkFilter = WalkFilter::values(&[
        NodeKind::ChainExpression,
        NodeKind::CallExpression,
        NodeKind::NewExpression,
        NodeKind::TaggedTemplateExpression,
    ]);

    fn target(&self, source: &str, mut rest: &str) -> Option<NodeId> {
        let mut parens = 0;
        loop {
            let offset = (source.len() - rest.len()) as u32;
            // Stripped parentheses must enclose the invocation, not a sequence
            // or member access that merely begins with it.
            if let Some(&id) = self.candidates.get(&offset)
                && (parens == 0 || hold_only(source.get(self.ast.span(id).end as usize..)?, parens))
            {
                return Some(id);
            }
            rest = skip_trivia(rest.strip_prefix('(')?);
            parens += 1;
        }
    }
}

/// Whether the enclosing parentheses hold only the expression, apart from
/// trivia and TypeScript suffixes such as `(f()!)` or `(f() as T)`.
fn hold_only(mut rest: &str, mut parentheses: u32) -> bool {
    while parentheses > 0 {
        rest = skip_trivia(rest);
        if let Some(tail) = rest.strip_prefix(')') {
            rest = tail;
            parentheses -= 1;
        } else if let Some(tail) = rest.strip_prefix('!')
            && !tail.starts_with('=')
        {
            rest = tail;
        } else {
            // The end of a type is not known here.
            return rest.starts_with("as ") || rest.starts_with("satisfies ");
        }
    }
    true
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

impl NodeVisitor for PureCandidates<'_, '_> {
    fn enter(&mut self, node: NodeId) -> WalkAction {
        let ast = self.ast;
        match ast.kind_data(node) {
            NodeKindData::ChainExpression(chain) => {
                // Parenthesizing a call in the middle of a chain would end it.
                let mut expr = chain.expression(ast);
                // The calls that no `?.` comes before yet.
                let mut calls = Vec::new();
                loop {
                    let (inner, optional) = match ast.expr_data(expr) {
                        ExprData::MemberExpression(member) => {
                            (member.object(ast), member.optional(ast))
                        }
                        ExprData::CallExpression(call) => (call.callee(ast), call.optional(ast)),
                        _ => break,
                    };
                    if optional {
                        for call in calls.drain(..) {
                            self.chained.insert(call);
                        }
                    }
                    expr = inner;
                    if let ExprData::CallExpression(call) = ast.expr_data(expr) {
                        calls.push(call.node_id());
                    }
                }
                return WalkAction::Continue;
            }
            NodeKindData::CallExpression(_) if !self.chained.contains(node) => {}
            NodeKindData::TaggedTemplateExpression(_) | NodeKindData::NewExpression(_) => {}
            _ => return WalkAction::Continue,
        }
        self.candidates.entry(ast.span(node).start).or_insert(node);
        WalkAction::Continue
    }
}

/// Whether a pure annotation (`/* @__PURE__ */`, `/* #__PURE__ */`,
/// `/** @__PURE__ */`, `// #__PURE__`, etc.) comes right before `span`, the
/// span of a call or a `new` expression, also before parentheses that hold
/// only the expression, as in `/* #__PURE__ */ (f())`.
pub(super) fn pure_annotation(ast: &Ast<'_>, span: Span) -> bool {
    annotated_expression(ast, span, Comment::is_pure)
}

fn annotated_expression(
    ast: &Ast<'_>,
    span: Span,
    matches: impl Fn(&Comment, &str) -> bool,
) -> bool {
    if ast.comments().is_empty() {
        return false;
    }
    if annotated_before(ast, span.start, &matches) {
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
    if before >= span.start || !annotated_before(ast, before, matches) {
        return false;
    }
    let parentheses = source[before as usize..span.start as usize]
        .iter()
        .filter(|byte| **byte == b'(')
        .count() as u32;
    ast.source()
        .get(span.end as usize..)
        .is_some_and(|rest| hold_only(rest, parentheses))
}

/// Whether a pure or no-side-effects annotation comes right before `start`.
pub(super) fn has_annotation_before(ast: &Ast<'_>, start: u32) -> bool {
    annotated_before(ast, start, is_pure_or_no_side_effects)
}

/// Whether a comment matching `matches` comes right before `start`, with only
/// whitespace and other comments between them.
fn annotated_before(ast: &Ast<'_>, start: u32, matches: impl Fn(&Comment, &str) -> bool) -> bool {
    let comments = ast.comments();
    if comments.is_empty() {
        return false;
    }
    let before = comments.partition_point(|comment| comment.span.end <= start);
    annotated_before_in(ast, &comments[..before], start, matches)
}

fn annotated_before_in(
    ast: &Ast<'_>,
    comments: &[Comment],
    start: u32,
    matches: impl Fn(&Comment, &str) -> bool,
) -> bool {
    if comments.is_empty() {
        return false;
    }
    let source_str = ast.source();
    let source = source_str.as_bytes();
    let mut end = start;
    for comment in comments.iter().rev() {
        if !source[comment.span.end as usize..end as usize]
            .iter()
            .all(u8::is_ascii_whitespace)
        {
            return false;
        }
        if matches(comment, source_str) {
            return true;
        }
        end = comment.span.start;
    }
    false
}

/// Whether a comment falls inside `span`, or a pure / no-side-effects
/// annotation falls right before `start`.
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
            return annotated_before(ast, start, is_pure_or_no_side_effects);
        }
    } else if start > span.start {
        return annotated_before(ast, start, is_pure_or_no_side_effects);
    }
    if first == 0 {
        return false;
    }
    let before = if comments[first - 1].span.end <= start {
        first
    } else {
        comments[..first].partition_point(|comment| comment.span.end <= start)
    };
    annotated_before_in(ast, &comments[..before], start, is_pure_or_no_side_effects)
}

/// Whether a `/* #__PURE__ */` or `/* #__NO_SIDE_EFFECTS__ */` annotation
/// is in `span`, as the code generator recognizes it.
pub(super) fn has_annotation(ast: &Ast<'_>, span: Span) -> bool {
    let comments = ast.comments();
    if comments.is_empty() {
        return false;
    }
    let source = ast.source();
    let first = comments.partition_point(|comment| comment.span.start < span.start);
    comments[first..]
        .iter()
        .take_while(|comment| comment.span.end <= span.end)
        .any(|comment| is_pure_or_no_side_effects(comment, source))
}
