//! Drops redundant `new` on standard global constructors (`pristine_globals`).
//!
//! Applies to unshadowed, unmodified `Object`, `Array`, `Function`, `Error`
//! subclasses, and `RegExp` (with string arguments).
//!
//! ```js
//! // Before
//! throw new Error("fail");
//! const list = new Array(1, 2);
//!
//! // After
//! throw Error("fail");
//! const list = Array(1, 2);
//! ```

use swc_next_ecma_ast::{ArgumentData, Ast, Expr, GetSpan, NewExpression};

use super::{
    Compressor,
    types::{PrimitiveType, primitive_type},
    value::skip_parentheses,
};

/// Returns the index of `name` if it is a global constructor that creates the
/// same object whether called with or without `new`: when `NewTarget` is
/// undefined, each uses the active function instead. `RegExp` is the exception
/// for one argument; see `regexp_arguments`.
#[inline]
pub(super) fn constructor_index(name: &[u8]) -> Option<usize> {
    let first = *name.first()?;
    if !(b'A'..=b'U').contains(&first) {
        return None;
    }
    Some(match name {
        b"Object" => 0,
        b"Array" => 1,
        b"Function" => 2,
        b"Error" => 3,
        b"AggregateError" => 4,
        b"EvalError" => 5,
        b"RangeError" => 6,
        b"ReferenceError" => 7,
        b"SyntaxError" => 8,
        b"TypeError" => 9,
        b"URIError" => 10,
        b"RegExp" => REGEXP,
        _ => return None,
    })
}

/// The index of `RegExp` in [`constructor_index`].
pub(super) const REGEXP: usize = 11;

impl Compressor {
    /// Rewrites `new Error(a)` as `Error(a)` when `Error` is an unshadowed
    /// global constructor from [`constructor_index`].
    pub(super) fn drop_new(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        new: NewExpression,
    ) -> Option<Expr> {
        let callee = new.callee(ast);
        let index = *self
            .candidates
            .constructors
            .get(&skip_parentheses(ast, callee).node_id())?;
        if index == REGEXP && !regexp_arguments(ast, new) {
            return None;
        }
        let span = node.span(ast);
        let arguments = new.arguments(ast);
        let type_arguments = new.type_arguments(ast);
        Some(Expr::CallExpression(ast.call_expression(
            span,
            callee,
            type_arguments,
            arguments,
            false,
            false,
        )))
    }
}

/// Whether `RegExp(...)` creates a new object like `new RegExp(...)`.
///
/// A call returns its first argument when that is a regular expression
/// whose `constructor` is `RegExp` and the flags are undefined. A string
/// pattern or string flags rule this out.
fn regexp_arguments(ast: &Ast<'_>, new: NewExpression) -> bool {
    let mut arguments = new
        .arguments(ast)
        .iter()
        .map(|id| ast.get_node_in_sub_range(id));
    let string = |argument| match ast.argument_data(argument) {
        ArgumentData::Expr(expr) => primitive_type(ast, expr) == Some(PrimitiveType::String),
        ArgumentData::SpreadElement(_) => false,
    };
    let Some(pattern) = arguments.next() else {
        return true;
    };
    if matches!(ast.argument_data(pattern), ArgumentData::SpreadElement(_)) {
        return false;
    }
    string(pattern) || arguments.next().is_some_and(string)
}
