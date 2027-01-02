//! Comment annotation helpers (`/* #__PURE__ */`, `/* #__NO_SIDE_EFFECTS__ */`)
//! shared across compression passes.
//!
//! Pure, no-inline, and no-side-effects annotations are classified and bound
//! onto AST node flags by `swc_next_ecma_parser`; this module drops pure
//! comment records before compression so they do not block comment-sensitive
//! passes or drift onto neighboring nodes, and checks remaining
//! `/* #__NO_SIDE_EFFECTS__ */` comments before removing declarations.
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

use swc_next_ecma_ast::{Ast, Comment, Expr, ExprData, Span};

/// Removes `/* #__PURE__ */` and `/* @__PURE__ */` comment records from
/// `ast.comments()` before compression (`CallExpression::pure` and
/// `NewExpression::pure` were already populated at parse time).
pub(super) fn strip_pure_comments(ast: &mut Ast<'_>) {
    let source = ast.source();
    if ast.comments().iter().any(|comment| comment.is_pure(source)) {
        ast.retain_comments(|comment| !comment.is_pure(source));
    }
}

/// Whether `expr` is a function or arrow function marked `no_side_effects`.
#[inline]
pub(super) fn expr_has_no_side_effects(ast: &Ast<'_>, expr: Expr) -> bool {
    match ast.expr_data(expr) {
        ExprData::Function(func) => func.no_side_effects(ast),
        ExprData::ArrowFunctionExpression(arrow) => arrow.no_side_effects(ast),
        _ => false,
    }
}

#[inline]
fn comments_in<'a>(ast: &'a Ast<'_>, span: Span) -> &'a [Comment] {
    let comments = ast.comments();
    if comments.is_empty() || span.end <= span.start {
        return &[];
    }
    let start = comments.partition_point(|comment| comment.span.start < span.start);
    let len = comments[start..].partition_point(|comment| comment.span.end <= span.end);
    &comments[start..start + len]
}

/// Whether a `/* #__NO_SIDE_EFFECTS__ */` or `/* @__NO_SIDE_EFFECTS__ */`
/// annotation comes right before `start`, with only whitespace and other
/// comments between them.
pub(super) fn has_no_side_effects_before(ast: &Ast<'_>, start: u32) -> bool {
    let comments = ast.comments();
    if comments.is_empty() {
        return false;
    }
    let before = comments.partition_point(|comment| comment.span.end <= start);
    let source_str = ast.source();
    let source = source_str.as_bytes();
    let mut end = start;
    for comment in comments[..before].iter().rev() {
        if !source[comment.span.end as usize..end as usize]
            .iter()
            .all(u8::is_ascii_whitespace)
        {
            return false;
        }
        if comment.is_no_side_effects(source_str) {
            return true;
        }
        end = comment.span.start;
    }
    false
}

/// Whether a comment falls inside `span`, or a `/* #__NO_SIDE_EFFECTS__ */`
/// annotation falls right before `start`.
#[inline]
pub(super) fn has_comments(ast: &Ast<'_>, span: Span, start: u32) -> bool {
    !comments_in(ast, span).is_empty() || has_no_side_effects_before(ast, start)
}

/// Whether a `/* #__NO_SIDE_EFFECTS__ */` annotation lies within `span`.
#[inline]
pub(super) fn has_annotation(ast: &Ast<'_>, span: Span) -> bool {
    let source = ast.source();
    comments_in(ast, span)
        .iter()
        .any(|comment| comment.is_no_side_effects(source))
}
