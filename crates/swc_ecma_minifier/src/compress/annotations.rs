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
use swc_next_ecma_ast::{
    Ast, CallExpression, CommentKind, ExprData, NewExpression, NodeId, NodeKindData, Span, Visit,
};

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

/// Moves the `/* #__PURE__ */` annotations of calls and `new` expressions to
/// their AST nodes, and removes the annotations that no longer come right
/// before a call or a `new` expression, because compression removed the
/// expression that they annotated. The code generator prints a comment before
/// the first node that starts after it, so a comment would mark other code as
/// pure when compression moved its call, as in `!a ? /* #__PURE__ */ f() : g()`
/// to `a ? g() : f()`, or removed the parentheses around it, as in
/// `(/* #__PURE__ */ f()).g()`. The code generator prints the annotation of
/// a marked call or `new` node before it, in parentheses when needed.
pub(super) fn drop_stale_annotations(ast: &mut Ast<'_>) {
    let source = ast.source().as_bytes();
    let is_pure = |comment: &swc_next_ecma_ast::Comment| {
        comment.kind == CommentKind::Block
            && matches!(
                ast.get_utf8(comment.value(source)).as_bytes().trim_ascii(),
                b"@__PURE__" | b"#__PURE__"
            )
    };
    if !ast.comments().iter().any(is_pure) {
        return;
    }
    let mut calls = PureCandidates {
        ast,
        candidates: FxHashMap::default(),
        chained: FxHashSet::default(),
    };
    calls.visit_program(ast.root_program());
    let candidates = calls.candidates;
    let mut marked = Vec::new();
    // An annotation applies to the first code after it, past white space
    // and the comments that follow it.
    let comments = ast.comments();
    let mut kept = vec![true; comments.len()];
    // The start of the next comment, and the code that it applies to.
    let mut next: Option<(u32, u32)> = None;
    for index in (0..comments.len()).rev() {
        let comment = comments[index];
        let rest = &source[comment.span.end as usize..];
        let first = comment.span.end
            + rest
                .iter()
                .position(|byte| !byte.is_ascii_whitespace())
                .unwrap_or(rest.len()) as u32;
        let applies_to = match next {
            Some((start, applies_to)) if start == first => applies_to,
            _ => first,
        };
        next = Some((comment.span.start, applies_to));
        if !is_pure(&comment) {
            continue;
        }
        kept[index] = false;
        // An annotation before parentheses, as in `/* #__PURE__ */ (f())`,
        // applies to the call or `new` expression that they hold, but not to
        // `f()` in `/* #__PURE__ */ (f().a)`.
        let mut start = applies_to;
        let mut parentheses = 0;
        let candidate = loop {
            if let Some(candidate) = candidates.get(&start)
                && (parentheses == 0 || hold_only(source, candidate.span(ast).end, parentheses))
            {
                break Some(*candidate);
            }
            if source.get(start as usize) != Some(&b'(') {
                break None;
            }
            parentheses += 1;
            start += 1;
            start += source[start as usize..]
                .iter()
                .take_while(|byte| byte.is_ascii_whitespace())
                .count() as u32;
        };
        marked.extend(candidate);
    }
    let mut retained = ArenaVec::new_in(ast.allocator());
    for (comment, kept) in comments.iter().zip(kept) {
        if kept {
            retained.push(*comment);
        }
    }
    ast.set_attached_comments(retained);
    for candidate in marked {
        match candidate {
            PureCandidate::Call(call) => call.set_pure(ast, true),
            PureCandidate::New(new_expr) => new_expr.set_pure(ast, true),
        }
    }
}

/// Whether the innermost `parentheses` pairs of parentheses around an
/// expression that ends at `end` hold only the expression, besides comments and
/// the TypeScript syntax after it, as in `(f() as T)` and `(f()!)`.
fn hold_only(source: &[u8], end: u32, mut parentheses: u32) -> bool {
    let mut rest = &source[end as usize..];
    while parentheses > 0 {
        let length = match rest {
            [b')', ..] => {
                parentheses -= 1;
                1
            }
            [byte, ..] if byte.is_ascii_whitespace() => 1,
            [b'!', after, ..] if *after != b'=' => 1,
            [b'/', b'*', comment @ ..] => {
                let Some(length) = comment.windows(2).position(|end| end == b"*/") else {
                    return false;
                };
                length + 4
            }
            [b'/', b'/', comment @ ..] => {
                comment.iter().take_while(|byte| **byte != b'\n').count() + 2
            }
            // The end of a type is not known here.
            _ => return rest.starts_with(b"as ") || rest.starts_with(b"satisfies "),
        };
        rest = &rest[length..];
    }
    true
}

#[derive(Clone, Copy)]
enum PureCandidate {
    Call(CallExpression),
    New(NewExpression),
}

impl PureCandidate {
    fn span(self, ast: &Ast<'_>) -> Span {
        match self {
            Self::Call(call) => ast.span(call.node_id()),
            Self::New(new_expr) => ast.span(new_expr.node_id()),
        }
    }
}

/// Collects the outermost call or `new` expression that starts at each position
/// in a tree.
struct PureCandidates<'a, 'b> {
    ast: &'b Ast<'a>,
    candidates: FxHashMap<u32, PureCandidate>,
    /// Calls in the middle of an optional chain, as `a?.b()` in
    /// `a?.b().c`, found before they are entered. The parentheses that the
    /// code generator prints around a marked call would end the chain. A
    /// call before the first `?.`, as `a()` in `a()?.b`, is not one of them.
    chained: FxHashSet<NodeId>,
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
                        self.chained.extend(calls.drain(..));
                    }
                    expr = inner;
                    if let ExprData::CallExpression(call) = ast.expr_data(expr) {
                        calls.push(call.node_id());
                    }
                }
            }
            // A call is entered before the calls in its callee.
            NodeKindData::CallExpression(call) if !self.chained.contains(&call.node_id()) => {
                self.candidates
                    .entry(ast.span(call.node_id()).start)
                    .or_insert(PureCandidate::Call(call));
            }
            NodeKindData::NewExpression(new_expr) => {
                self.candidates
                    .entry(ast.span(new_expr.node_id()).start)
                    .or_insert(PureCandidate::New(new_expr));
            }
            _ => {}
        }
    }
}

/// Whether any block comment in `ast` is a `@__PURE__` or `#__PURE__`
/// annotation. Computed once per compression pass to skip comment binary
/// searches when no pure annotations exist in the file.
pub(super) fn has_any_pure_annotation(ast: &Ast<'_>) -> bool {
    let comments = ast.comments();
    if comments.is_empty() {
        return false;
    }
    let source = ast.source().as_bytes();
    comments.iter().any(|comment| {
        comment.kind == CommentKind::Block && {
            let value = ast.get_utf8(comment.value(source)).as_bytes().trim_ascii();
            PURE_ANNOTATIONS.contains(&value)
        }
    })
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
    if before >= span.start || !annotated_before(ast, before, annotations) {
        return false;
    }
    let parentheses = source[before as usize..span.start as usize]
        .iter()
        .filter(|byte| **byte == b'(')
        .count() as u32;
    hold_only(source, span.end, parentheses)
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
