//! Simplifies calls and `new` expressions on standard global constructors
//! (`pristine_globals`).
//!
//! Drops redundant `new` on `Object`, `Array`, `Function`, `Error` subclasses,
//! and `RegExp` (with string arguments); replaces empty or safe `Array(...)`
//! calls with array literals and empty `Object()` calls with `{}`; shortens
//! `Boolean(...)`, `Number(...)`, and `String(...)` conversions when safe;
//! omits zero-length arguments on standard typed array constructors; and
//! unwraps `Object(expr)(...)` indirect calls.
//!
//! ```js
//! // Before
//! throw new Error("fail");
//! const list = new Array(0);
//! const flag = Boolean(x);
//! const buf = new Uint32Array(0);
//! Object(mod.run)(x);
//!
//! // After
//! throw Error("fail");
//! const list = [];
//! const flag = !!x;
//! const buf = new Uint32Array;
//! (0, mod.run)(x);
//! ```

use swc_next_allocator::wtf8::{Wtf8, Wtf8Buf};
use swc_next_ecma_ast::{
    Argument, ArgumentData, Ast, BinaryOperator, CallExpression, Expr, ExprData, GetSpan,
    IdentifierReference, MemberExpression, NewExpression, Span, SubRange, UnaryOperator,
};

use super::{
    Compressor,
    booleans::Context,
    calls, dead_code,
    types::{PrimitiveType, primitive_type},
    unbound_value,
    value::{self, Value, skip_parentheses},
};

/// The index of `Object` in [`constructor_index`].
const OBJECT: usize = 0;

/// The index of `Array` in [`constructor_index`].
const ARRAY: usize = 1;

/// The index of `RegExp` in [`constructor_index`].
const REGEXP: usize = 11;

/// The first index of standard typed array constructors in [`constructor_index`].
///
/// Indices below `TYPED_ARRAY_START` create the same object whether called
/// with or without `new` (with `RegExp`'s argument check). Indices in
/// `TYPED_ARRAY_START..TYPED_ARRAY_END` are typed array constructors, which
/// always require `new`.
const TYPED_ARRAY_START: usize = 12;

/// One past the last standard typed array constructor index.
const TYPED_ARRAY_END: usize = 24;

const MAX_SAFE_INTEGER_U64: u64 = (1u64 << 53) - 1;
const MAX_SAFE_INTEGER: f64 = MAX_SAFE_INTEGER_U64 as f64;

/// Primitive wrapper constructors where `new` cannot be dropped, only direct
/// calls can be shortened.
const BOOLEAN: usize = 24;
pub(super) const NUMBER: usize = 25;
const STRING: usize = 26;

/// Global numeric functions that are not constructors (`new` is never dropped).
const IS_NAN: usize = 27;
const IS_FINITE: usize = 28;
const PARSE_INT: usize = 29;
const PARSE_FLOAT: usize = 30;

/// Returns the index of `name` if it is a tracked global constructor or
/// standard numeric function.
///
/// Indices `0..12` are constructors where `new` can be dropped (`Object`,
/// `Array`, `Function`, `Error` subclasses, and `RegExp`); indices `12..24` are
/// standard typed array constructors; indices `24..27` are primitive wrapper
/// constructors (`Boolean`, `Number`, `String`); indices `27..31` are global
/// numeric functions (`isNaN`, `isFinite`, `parseInt`, `parseFloat`).
#[inline]
pub(super) fn constructor_index(name: &[u8]) -> Option<usize> {
    if !(5..=17).contains(&name.len()) {
        return None;
    }
    Some(match name[0] {
        b'A' => match name {
            b"Array" => ARRAY,
            b"AggregateError" => 4,
            _ => return None,
        },
        b'B' => match name {
            b"Boolean" => BOOLEAN,
            b"BigInt64Array" => 22,
            b"BigUint64Array" => 23,
            _ => return None,
        },
        b'E' => match name {
            b"Error" => 3,
            b"EvalError" => 5,
            _ => return None,
        },
        b'F' => match name {
            b"Function" => 2,
            b"Float16Array" => 19,
            b"Float32Array" => 20,
            b"Float64Array" => 21,
            _ => return None,
        },
        b'I' => match name {
            b"Int8Array" => 12,
            b"Int16Array" => 15,
            b"Int32Array" => 17,
            _ => return None,
        },
        b'N' if name == b"Number" => NUMBER,
        b'O' if name == b"Object" => OBJECT,
        b'R' => match name {
            b"RangeError" => 6,
            b"ReferenceError" => 7,
            b"RegExp" => REGEXP,
            _ => return None,
        },
        b'S' => match name {
            b"String" => STRING,
            b"SyntaxError" => 8,
            _ => return None,
        },
        b'T' if name == b"TypeError" => 9,
        b'U' => match name {
            b"URIError" => 10,
            b"Uint8Array" => 13,
            b"Uint8ClampedArray" => 14,
            b"Uint16Array" => 16,
            b"Uint32Array" => 18,
            _ => return None,
        },
        b'i' => match name {
            b"isNaN" => IS_NAN,
            b"isFinite" => IS_FINITE,
            _ => return None,
        },
        b'p' => match name {
            b"parseInt" => PARSE_INT,
            b"parseFloat" => PARSE_FLOAT,
            _ => return None,
        },
        _ => return None,
    })
}

#[inline]
fn is_typed_array(index: usize) -> bool {
    (TYPED_ARRAY_START..TYPED_ARRAY_END).contains(&index)
}

impl Compressor {
    #[inline]
    fn constructor(&self, ast: &Ast<'_>, callee: Expr) -> Option<usize> {
        let callee = skip_parentheses(ast, callee);
        let ExprData::IdentifierReference(ident) = ast.expr_data(callee) else {
            return None;
        };
        if !self.candidates.constructors.contains(callee.node_id()) {
            return None;
        }
        constructor_index(ast.get_utf8(ident.name(ast)).as_bytes())
    }

    #[inline]
    fn is_object_constructor(&self, ast: &Ast<'_>, callee: Expr) -> bool {
        let callee = skip_parentheses(ast, callee);
        let ExprData::IdentifierReference(ident) = ast.expr_data(callee) else {
            return false;
        };
        self.candidates.constructors.contains(callee.node_id())
            && ident.name(ast).len() == 6
            && ast.get_utf8(ident.name(ast)) == "Object"
    }

    /// Simplifies a `new` expression on an unshadowed global constructor from
    /// [`constructor_index`].
    pub(super) fn compress_new(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        new: NewExpression,
    ) -> Option<Expr> {
        let callee = new.callee(ast);
        let index = self.constructor(ast, callee)?;
        if index == OBJECT
            && new.type_arguments(ast).is_none()
            && is_empty_object_arguments(ast, new.arguments(ast))
        {
            return Some(ast.expr_object_expression(node.span(ast), SubRange::empty()));
        }
        if index == ARRAY
            && new.type_arguments(ast).is_none()
            && let Some(array) = array_literal(ast, node.span(ast), new.arguments(ast))
        {
            return Some(array);
        }
        if index >= TYPED_ARRAY_START {
            if is_typed_array(index) && is_zero_typed_array_length(ast, new.arguments(ast)) {
                new.set_arguments(ast, SubRange::empty());
            }
            return None;
        }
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

    /// Simplifies a non-optional, untyped call whose callee is a tracked global
    /// constructor identifier.
    #[inline(never)]
    pub(super) fn compress_builtin_ident_call(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        ident: IdentifierReference,
        context: Context,
    ) -> Option<Expr> {
        let span = node.span(ast);
        let arguments = call.arguments(ast);
        match ast.get_utf8(ident.name(ast)).as_bytes() {
            b"Array" => array_literal(ast, span, arguments),
            b"Object" if is_empty_object_arguments(ast, arguments) => {
                Some(ast.expr_object_expression(span, SubRange::empty()))
            }
            b"Boolean" => self.shorten_boolean_call(ast, span, arguments, context),
            b"Number" => self.shorten_number_call(ast, span, arguments),
            b"String" => self.shorten_string_call(ast, span, arguments),
            b"isNaN" if self.options.evaluate => self.fold_is_nan(ast, span, arguments),
            b"isFinite" if self.options.evaluate => self.fold_is_finite(ast, span, arguments),
            b"parseInt" if self.options.evaluate => self.fold_parse_int(ast, span, arguments),
            b"parseFloat" if self.options.evaluate => self.fold_parse_float(ast, span, arguments),
            _ => None,
        }
    }

    /// Folds constant calls to `Number.isNaN`, `Number.isFinite`,
    /// `Number.isInteger`, `Number.isSafeInteger`, `Number.parseInt`, and
    /// `Number.parseFloat` when `Number` is unshadowed and unmodified.
    pub(super) fn compress_number_static_call(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        member: MemberExpression,
    ) -> Option<Expr> {
        if member.optional(ast) || call.optional(ast) || call.type_arguments(ast).is_some() {
            return None;
        }
        let receiver = skip_parentheses(ast, member.object(ast));
        let ExprData::IdentifierReference(ident) = ast.expr_data(receiver) else {
            return None;
        };
        if !self.candidates.constructors.contains(receiver.node_id())
            || ident.name(ast).len() != 6
            || ast.get_utf8(ident.name(ast)) != "Number"
        {
            return None;
        }
        let method = calls::property_name(ast, member)?;
        let span = node.span(ast);
        let arguments = call.arguments(ast);
        match method {
            "isNaN" => self.fold_number_predicate(ast, span, arguments, f64::is_nan),
            "isFinite" => self.fold_number_predicate(ast, span, arguments, f64::is_finite),
            "isInteger" => self.fold_number_predicate(ast, span, arguments, |n| {
                n.is_finite() && n.fract() == 0.0
            }),
            "isSafeInteger" => self.fold_number_predicate(ast, span, arguments, |n| {
                n.is_finite() && n.fract() == 0.0 && n.abs() <= MAX_SAFE_INTEGER
            }),
            "parseInt" => self.fold_parse_int(ast, span, arguments),
            "parseFloat" => self.fold_parse_float(ast, span, arguments),
            _ => None,
        }
    }

    /// Simplifies a call expression involving unshadowed global constructors:
    /// - replaces `Array()` / `Array(0)` / safe `Array(...)` with an array literal,
    /// - replaces `Object()` / `Object(null)` / `Object(void 0)` with `{}`,
    /// - shortens `Boolean(...)`, `Number(...)`, and `String(...)` calls,
    /// - unwraps `Object(expr)(...)` into `(0, expr)(...)` (or `expr(...)`).
    pub(super) fn compress_builtin_call(
        &mut self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        context: Context,
    ) -> Option<Expr> {
        if call.optional(ast) {
            return None;
        }
        let callee = call.callee(ast);
        let inner = skip_parentheses(ast, callee);
        match ast.expr_data(inner) {
            ExprData::IdentifierReference(ident) => {
                if !self.candidates.constructors.contains(inner.node_id())
                    || call.type_arguments(ast).is_some()
                {
                    return None;
                }
                return self.compress_builtin_ident_call(ast, node, call, ident, context);
            }
            ExprData::MemberExpression(member) => {
                if self.options.evaluate
                    && self.options.target >= 2015
                    && self.candidates.number_static_safe
                {
                    return self.compress_number_static_call(ast, node, call, member);
                }
                return None;
            }
            ExprData::CallExpression(_) => {}
            _ => return None,
        }
        self.unwrap_object_call(ast, call, callee, inner);
        None
    }

    /// Unwraps `Object(expr)(...)` indirect calls into `(0, expr)(...)` (or
    /// `expr(...)`).
    pub(super) fn unwrap_object_call(
        &self,
        ast: &mut Ast<'_>,
        call: CallExpression,
        callee: Expr,
        inner: Expr,
    ) {
        let mut target = inner;
        let mut unwrapped = false;
        while let ExprData::CallExpression(inner) = ast.expr_data(skip_parentheses(ast, target)) {
            if inner.optional(ast)
                || inner.type_arguments(ast).is_some()
                || !self.is_object_constructor(ast, inner.callee(ast))
            {
                break;
            }
            let Some(argument) = single_expr_argument(ast, inner.arguments(ast)) else {
                break;
            };
            target = argument;
            unwrapped = true;
        }
        if unwrapped {
            let span = callee.span(ast);
            let replacement = if dead_code::is_reference(ast, target) {
                unbound_value(ast, span, target)
            } else {
                target
            };
            call.set_callee(ast, replacement);
        }
    }

    fn shorten_boolean_call(
        &mut self,
        ast: &mut Ast<'_>,
        span: Span,
        arguments: SubRange<Argument>,
        context: Context,
    ) -> Option<Expr> {
        match arguments.len() {
            0 => self.value_expr(ast, span, Value::Boolean(false)),
            1 => {
                let arg = single_expr_argument(ast, arguments)?;
                if let Some(boolean) = Value::of(ast, arg).and_then(Value::to_boolean) {
                    return self.value_expr(ast, span, Value::Boolean(boolean));
                }
                if context.unused || (context.truthy && self.options.booleans) {
                    return Some(self.compress_moved(ast, arg, context.flags()));
                }
                if primitive_type(ast, arg) == Some(PrimitiveType::Boolean) {
                    return Some(arg);
                }
                let inner = Expr::UnaryExpression(ast.unary_expression(
                    span,
                    arg,
                    UnaryOperator::LogicalNot,
                ));
                let outer_unary = ast.unary_expression(span, inner, UnaryOperator::LogicalNot);
                let outer = Expr::UnaryExpression(outer_unary);
                if self.options.booleans
                    && let Some(shortened) = self.compress_not(ast, outer, outer_unary, context)
                {
                    return Some(shortened);
                }
                Some(outer)
            }
            _ => None,
        }
    }

    fn shorten_number_call(
        &self,
        ast: &mut Ast<'_>,
        span: Span,
        arguments: SubRange<Argument>,
    ) -> Option<Expr> {
        match arguments.len() {
            0 => self.value_expr(ast, span, Value::Number(0.0)),
            1 => {
                let arg = single_expr_argument(ast, arguments)?;
                if primitive_type(ast, arg) == Some(PrimitiveType::Number) {
                    return Some(arg);
                }
                let safe = matches!(
                    primitive_type(ast, arg),
                    Some(PrimitiveType::String | PrimitiveType::Boolean)
                ) || matches!(Value::of(ast, arg), Some(Value::Null | Value::Undefined));
                if !safe {
                    return None;
                }
                if self.options.evaluate
                    && let Some(number) = Value::of(ast, arg).and_then(Value::to_number)
                    && let Some(folded) = self.value_expr(ast, span, Value::Number(number))
                {
                    return Some(folded);
                }
                Some(Expr::UnaryExpression(ast.unary_expression(
                    span,
                    arg,
                    UnaryOperator::Positive,
                )))
            }
            _ => None,
        }
    }

    fn shorten_string_call(
        &self,
        ast: &mut Ast<'_>,
        span: Span,
        arguments: SubRange<Argument>,
    ) -> Option<Expr> {
        match arguments.len() {
            0 => self.value_expr(ast, span, Value::String(Wtf8::from_str(""))),
            1 => {
                let arg = single_expr_argument(ast, arguments)?;
                if primitive_type(ast, arg) == Some(PrimitiveType::String) {
                    return Some(arg);
                }
                let safe = matches!(
                    primitive_type(ast, arg),
                    Some(PrimitiveType::Number | PrimitiveType::Boolean)
                ) || matches!(Value::of(ast, arg), Some(Value::Null | Value::Undefined));
                if !safe {
                    return None;
                }
                let empty = self.value_expr(ast, span, Value::String(Wtf8::from_str("")))?;
                let binary = ast.binary_expression(span, empty, arg, BinaryOperator::Add);
                let expr = Expr::BinaryExpression(binary);
                if self.options.evaluate
                    && let Some(folded) = self.fold_binary(ast, expr, binary)
                {
                    return Some(folded);
                }
                Some(expr)
            }
            _ => None,
        }
    }

    fn fold_is_nan(
        &self,
        ast: &mut Ast<'_>,
        span: Span,
        arguments: SubRange<Argument>,
    ) -> Option<Expr> {
        let result = match arguments.len() {
            0 => true,
            1 => {
                let arg = single_expr_argument(ast, arguments)?;
                Value::of(ast, arg)?.to_number()?.is_nan()
            }
            _ => return None,
        };
        self.value_expr(ast, span, Value::Boolean(result))
    }

    fn fold_is_finite(
        &self,
        ast: &mut Ast<'_>,
        span: Span,
        arguments: SubRange<Argument>,
    ) -> Option<Expr> {
        let result = match arguments.len() {
            0 => false,
            1 => {
                let arg = single_expr_argument(ast, arguments)?;
                Value::of(ast, arg)?.to_number()?.is_finite()
            }
            _ => return None,
        };
        self.value_expr(ast, span, Value::Boolean(result))
    }

    fn fold_number_predicate(
        &self,
        ast: &mut Ast<'_>,
        span: Span,
        arguments: SubRange<Argument>,
        predicate: impl FnOnce(f64) -> bool,
    ) -> Option<Expr> {
        let result = match arguments.len() {
            0 => false,
            1 => {
                let arg = single_expr_argument(ast, arguments)?;
                match Value::of(ast, arg)? {
                    Value::Number(n) => predicate(n),
                    _ => false,
                }
            }
            _ => return None,
        };
        self.value_expr(ast, span, Value::Boolean(result))
    }

    fn fold_parse_int(
        &self,
        ast: &mut Ast<'_>,
        span: Span,
        arguments: SubRange<Argument>,
    ) -> Option<Expr> {
        if arguments.len() > 2 {
            return None;
        }
        let mut iter = arguments.iter();
        let Some(first_id) = iter.next() else {
            return self.value_expr(ast, span, Value::Number(f64::NAN));
        };
        let ArgumentData::Expr(first_expr) =
            ast.argument_data(ast.get_node_in_sub_range(first_id))
        else {
            return None;
        };
        let first_val = Value::of(ast, first_expr)?;
        let radix_val = match iter.next() {
            None => None,
            Some(second_id) => {
                let ArgumentData::Expr(second_expr) =
                    ast.argument_data(ast.get_node_in_sub_range(second_id))
                else {
                    return None;
                };
                Some(Value::of(ast, second_expr)?.to_number()?)
            }
        };
        let mut buf = Wtf8Buf::new();
        first_val.push_string(&mut buf)?;
        let text = buf.as_str()?;
        let parsed = parse_int_str(text, radix_val)?;
        self.value_expr(ast, span, Value::Number(parsed))
    }

    fn fold_parse_float(
        &self,
        ast: &mut Ast<'_>,
        span: Span,
        arguments: SubRange<Argument>,
    ) -> Option<Expr> {
        if arguments.len() > 1 {
            return None;
        }
        let Some(first_id) = arguments.iter().next() else {
            return self.value_expr(ast, span, Value::Number(f64::NAN));
        };
        let ArgumentData::Expr(first_expr) =
            ast.argument_data(ast.get_node_in_sub_range(first_id))
        else {
            return None;
        };
        let first_val = Value::of(ast, first_expr)?;
        let mut buf = Wtf8Buf::new();
        first_val.push_string(&mut buf)?;
        let text = buf.as_str()?;
        let parsed = parse_float_str(text)?;
        self.value_expr(ast, span, Value::Number(parsed))
    }

}

/// Whether `arguments` produces a fresh empty object when passed to `Object(...)`
/// or `new Object(...)`: zero arguments, or a single constant `null`/`undefined`.
fn is_empty_object_arguments(ast: &Ast<'_>, arguments: SubRange<Argument>) -> bool {
    if arguments.is_empty() {
        return true;
    }
    let Some(arg) = single_expr_argument(ast, arguments) else {
        return false;
    };
    matches!(Value::of(ast, arg), Some(Value::Null | Value::Undefined))
}

/// Returns the single argument expression when `arguments` has length 1 and is
/// not a spread element.
fn single_expr_argument(ast: &Ast<'_>, arguments: SubRange<Argument>) -> Option<Expr> {
    if arguments.len() != 1 {
        return None;
    }
    let id = arguments.iter().next()?;
    match ast.argument_data(ast.get_node_in_sub_range(id)) {
        ArgumentData::Expr(expr) => Some(expr),
        ArgumentData::SpreadElement(_) => None,
    }
}

/// Whether `arguments` is a single constant argument whose `ToIndex` is `0`.
///
/// Excludes `Value::BigInt` (`0n`), which throws a `TypeError` in `ToIndex`.
fn is_zero_typed_array_length(ast: &Ast<'_>, arguments: SubRange<Argument>) -> bool {
    let Some(arg) = single_expr_argument(ast, arguments) else {
        return false;
    };
    matches!(
        Value::of(ast, arg),
        Some(Value::Number(0.0) | Value::Undefined | Value::Null | Value::Boolean(false))
    )
}

/// Replaces `Array(...)` / `new Array(...)` arguments with an equivalent array
/// literal when safe and shorter.
pub(super) fn array_literal(
    ast: &mut Ast<'_>,
    span: Span,
    arguments: SubRange<Argument>,
) -> Option<Expr> {
    match arguments.len() {
        0 => Some(ast.expr_array_expression(span, SubRange::empty())),
        1 => {
            let id = arguments.iter().next()?;
            let argument = ast.get_node_in_sub_range(id);
            let ArgumentData::Expr(expr) = ast.argument_data(argument) else {
                return None;
            };
            match Value::of(ast, expr)? {
                Value::Number(0.0) => Some(ast.expr_array_expression(span, SubRange::empty())),
                Value::String(_)
                | Value::Boolean(_)
                | Value::Null
                | Value::Undefined
                | Value::BigInt => {
                    let elements = ast.add_sub_range([Some(argument)]);
                    Some(ast.expr_array_expression(span, elements))
                }
                Value::Number(_) => None,
            }
        }
        _ => {
            if arguments.iter().any(|id| {
                matches!(
                    ast.argument_data(ast.get_node_in_sub_range(id)),
                    ArgumentData::SpreadElement(_)
                )
            }) {
                return None;
            }
            let elements: Vec<_> = arguments
                .iter()
                .map(|id| Some(ast.get_node_in_sub_range(id)))
                .collect();
            let elements = ast.add_sub_range(elements);
            Some(ast.expr_array_expression(span, elements))
        }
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

/// ECMAScript `parseInt(text, radix)` for results exact in IEEE-754 (`<= 2^53 - 1`).
fn parse_int_str(text: &str, radix_val: Option<f64>) -> Option<f64> {
    let mut s = text.trim_start_matches(value::is_white_space);
    let mut neg = false;
    if let Some(rest) = s.strip_prefix('-') {
        neg = true;
        s = rest;
    } else if let Some(rest) = s.strip_prefix('+') {
        s = rest;
    }
    let mut r = radix_val.map_or(0, value::to_int32);
    let mut strip_prefix = true;
    if r != 0 {
        if !(2..=36).contains(&r) {
            return Some(f64::NAN);
        }
        if r != 16 {
            strip_prefix = false;
        }
    } else {
        r = 10;
    }
    if strip_prefix && (s.starts_with("0x") || s.starts_with("0X")) {
        s = &s[2..];
        r = 16;
    }
    let radix = r as u32;
    let mut acc = 0u64;
    let mut has_digit = false;
    for b in s.bytes() {
        let digit = match b {
            b'0'..=b'9' => u32::from(b - b'0'),
            b'a'..=b'z' => u32::from(b - b'a') + 10,
            b'A'..=b'Z' => u32::from(b - b'A') + 10,
            _ => break,
        };
        if digit >= radix {
            break;
        }
        has_digit = true;
        acc = acc
            .checked_mul(u64::from(radix))?
            .checked_add(u64::from(digit))?;
        if acc > MAX_SAFE_INTEGER_U64 {
            return None;
        }
    }
    if !has_digit {
        return Some(f64::NAN);
    }
    let value = acc as f64;
    Some(if neg { -value } else { value })
}

/// ECMAScript `parseFloat(text)`.
fn parse_float_str(text: &str) -> Option<f64> {
    let s = text.trim_start_matches(value::is_white_space);
    let (neg, rest) = if let Some(rest) = s.strip_prefix('-') {
        (true, rest)
    } else if let Some(rest) = s.strip_prefix('+') {
        (false, rest)
    } else {
        (false, s)
    };
    if rest.starts_with("Infinity") {
        return Some(if neg {
            f64::NEG_INFINITY
        } else {
            f64::INFINITY
        });
    }
    let bytes = rest.as_bytes();
    let mut pos = 0;
    while matches!(bytes.get(pos), Some(b'0'..=b'9')) {
        pos += 1;
    }
    let int_digits = pos;
    let mut frac_digits = 0;
    if bytes.get(pos) == Some(&b'.') {
        pos += 1;
        let start = pos;
        while matches!(bytes.get(pos), Some(b'0'..=b'9')) {
            pos += 1;
        }
        frac_digits = pos - start;
    }
    if int_digits == 0 && frac_digits == 0 {
        return Some(f64::NAN);
    }
    let mut end = pos;
    if matches!(bytes.get(pos), Some(b'e' | b'E')) {
        let mut exp_pos = pos + 1;
        if matches!(bytes.get(exp_pos), Some(b'+' | b'-')) {
            exp_pos += 1;
        }
        let exp_start = exp_pos;
        while matches!(bytes.get(exp_pos), Some(b'0'..=b'9')) {
            exp_pos += 1;
        }
        if exp_pos > exp_start {
            end = exp_pos;
        }
    }
    let val = rest[..end].parse::<f64>().ok()?;
    Some(if neg { -val } else { val })
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_ast::SourceType;
    use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
    use swc_next_ecma_parser::{NoTokenParserConfig, Options as ParserOptions, Parser};

    use crate::{CompressOptions, Minifier, MinifierOptions};

    fn minify_with(source: &str, source_type: SourceType, compress: CompressOptions) -> String {
        let allocator = Allocator::new();
        let parser_options = ParserOptions {
            source_type,
            ..ParserOptions::default()
        };
        let result = Parser::init(&allocator, source, parser_options, NoTokenParserConfig).parse();
        assert!(result.diagnostics.is_empty());
        let mut ast = result.ast;
        let options = MinifierOptions {
            compress: Some(compress),
            mangle: None,
        };
        Minifier::minify(&mut ast, options);
        let options = GeneratorOptions {
            minify: true,
            ..GeneratorOptions::default()
        };
        generate(&ast, options).code
    }

    fn minify(source: &str) -> String {
        let output = minify_with(source, SourceType::Module, CompressOptions::default());
        assert_eq!(
            minify_with(&output, SourceType::Module, CompressOptions::default()),
            output
        );
        output
    }

    fn minify_script(source: &str) -> String {
        let output = minify_with(source, SourceType::Script, CompressOptions::default());
        assert_eq!(
            minify_with(&output, SourceType::Script, CompressOptions::default()),
            output
        );
        output
    }

    fn no_pristine() -> CompressOptions {
        CompressOptions {
            pristine_globals: false,
            ..CompressOptions::default()
        }
    }

    #[test]
    fn object_indirect_calls() {
        assert_eq!(
            minify("function f(mod,x){return Object(mod.run)(x)}"),
            "function f(mod,x){return(0,mod.run)(x)}"
        );

        assert_eq!(
            minify("function f(){return Object(eval)(\"x\")}"),
            "function f(){return(0,eval)(\"x\")}"
        );

        assert_eq!(
            minify("function f(x){return Object(getFn())(x)}"),
            "function f(x){return getFn()(x)}"
        );

        assert_eq!(
            minify("function f(mod,x){return Object(Object(mod.run))(x)}"),
            "function f(mod,x){return(0,mod.run)(x)}"
        );

        assert_eq!(
            minify("function f(mod,x){return(new Object(mod.run))(x)}"),
            "function f(mod,x){return(0,mod.run)(x)}"
        );

        assert_eq!(
            minify("function f(a,x){return Object(a?.b)(x)}"),
            "function f(a,x){return(0,a?.b)(x)}"
        );

        assert_eq!(
            minify("function f(x){const m=getMod();return Object(m.run)(x)}"),
            "function f(x){return(0,getMod().run)(x)}"
        );

        assert_eq!(
            minify("function f(mod,x){const g=Object(mod.run);return g(x)}"),
            "function f(mod,x){return(0,mod.run)(x)}"
        );

        assert_eq!(
            minify("function f(){return Object(undefined)?.()}"),
            "function f(){return{}?.()}"
        );

        assert_eq!(
            minify("function f(mod,x){return Object(mod.run)?.(x)}"),
            "function f(mod,x){return Object(mod.run)?.(x)}"
        );

        assert_eq!(
            minify("function f(mod,x){return Object?.(mod.run)(x)}"),
            "function f(mod,x){return Object?.(mod.run)(x)}"
        );

        assert_eq!(
            minify("function f(mod,x){return Object(mod.run,1)(x)}"),
            "function f(mod,x){return Object(mod.run,1)(x)}"
        );

        assert_eq!(
            minify("function f(a,x){return Object(...a)(x)}"),
            "function f(a,x){return Object(...a)(x)}"
        );

        assert_eq!(
            minify("function f(Object,mod,x){return Object(mod.run)(x)}"),
            "function f(Object,mod,x){return Object(mod.run)(x)}"
        );

        assert_eq!(
            minify("Object=custom;function f(mod,x){return Object(mod.run)(x)}"),
            "function f(mod,x){return Object(mod.run)(x)}Object=custom;"
        );

        assert_eq!(
            minify_script("function f(mod,x){eval(s);return Object(mod.run)(x)}"),
            "function f(mod,x){return eval(s),Object(mod.run)(x)}"
        );

        assert_eq!(
            minify_script("with(o)Object(mod.run)(x);"),
            "with(o)Object(mod.run)(x);"
        );

        assert_eq!(
            minify_with(
                "function f(mod,x){return Object(mod.run)(x)}",
                SourceType::Module,
                no_pristine(),
            ),
            "function f(mod,x){return Object(mod.run)(x)}"
        );
    }

    #[test]
    fn typed_array_zero_length() {
        let typed_arrays = [
            "Int8Array",
            "Uint8Array",
            "Uint8ClampedArray",
            "Int16Array",
            "Uint16Array",
            "Int32Array",
            "Uint32Array",
            "Float16Array",
            "Float32Array",
            "Float64Array",
            "BigInt64Array",
            "BigUint64Array",
        ];
        for name in typed_arrays {
            assert_eq!(
                minify(&format!("function f(){{return new {name}(0)}}")),
                format!("function f(){{return new {name}}}")
            );
        }

        assert_eq!(
            minify("function f(){return new Uint32Array(-0)}"),
            "function f(){return new Uint32Array}"
        );

        assert_eq!(
            minify("function f(){return new Uint32Array(void 0)}"),
            "function f(){return new Uint32Array}"
        );

        assert_eq!(
            minify("function f(){return new Uint32Array(undefined)}"),
            "function f(){return new Uint32Array}"
        );

        assert_eq!(
            minify("function f(){return new Uint32Array(null)}"),
            "function f(){return new Uint32Array}"
        );

        assert_eq!(
            minify("function f(){return new Uint32Array(false)}"),
            "function f(){return new Uint32Array}"
        );

        assert_eq!(
            minify("function f(){return new Uint32Array(0).length}"),
            "function f(){return new Uint32Array().length}"
        );

        assert_eq!(
            minify("function f(){return new Uint32Array(0n)}"),
            "function f(){return new Uint32Array(0n)}"
        );

        assert_eq!(
            minify("function f(){return new BigInt64Array(0n)}"),
            "function f(){return new BigInt64Array(0n)}"
        );

        assert_eq!(
            minify("function f(){return new Uint32Array(1)}"),
            "function f(){return new Uint32Array(1)}"
        );

        assert_eq!(
            minify("function f(){return new Uint32Array(true)}"),
            "function f(){return new Uint32Array(!0)}"
        );

        assert_eq!(
            minify("function f(){return new Uint32Array(-1)}"),
            "function f(){return new Uint32Array(-1)}"
        );

        assert_eq!(
            minify("function f(n){return new Uint32Array(n)}"),
            "function f(n){return new Uint32Array(n)}"
        );

        assert_eq!(
            minify("function f(a){return new Uint32Array(...a)}"),
            "function f(a){return new Uint32Array(...a)}"
        );

        assert_eq!(
            minify("function f(Uint32Array){return new Uint32Array(0)}"),
            "function f(Uint32Array){return new Uint32Array(0)}"
        );

        assert_eq!(
            minify("Uint32Array=custom;function f(){return new Uint32Array(0)}"),
            "function f(){return new Uint32Array(0)}Uint32Array=custom;"
        );

        assert_eq!(
            minify_script("function f(){eval(s);return new Uint32Array(0)}"),
            "function f(){return eval(s),new Uint32Array(0)}"
        );

        assert_eq!(
            minify_with(
                "function f(){return new Uint32Array(0)}",
                SourceType::Module,
                no_pristine(),
            ),
            "function f(){return new Uint32Array(0)}"
        );
    }

    #[test]
    fn array_literals() {
        assert_eq!(
            minify("function f(){return new Array(0)}"),
            "function f(){return[]}"
        );

        assert_eq!(
            minify("function f(){return Array(0)}"),
            "function f(){return[]}"
        );

        assert_eq!(
            minify("function f(){return new Array(-0)}"),
            "function f(){return[]}"
        );

        assert_eq!(
            minify("function f(){return new Array()}"),
            "function f(){return[]}"
        );

        assert_eq!(
            minify("function f(){return Array()}"),
            "function f(){return[]}"
        );

        assert_eq!(minify("const a=new Array(0);use(a)"), "let a=[];use(a);");

        assert_eq!(minify("const a=Array(0);use(a)"), "let a=[];use(a);");

        assert_eq!(
            minify("function f(){return Array(\"a\")}"),
            "function f(){return[\"a\"]}"
        );

        assert_eq!(
            minify("function f(){return Array(void 0)}"),
            "function f(){return[void 0]}"
        );

        assert_eq!(
            minify("function f(){return Array(null)}"),
            "function f(){return[null]}"
        );

        assert_eq!(
            minify("function f(){return Array(false)}"),
            "function f(){return[!1]}"
        );

        assert_eq!(
            minify("function f(){return Array(0n)}"),
            "function f(){return[0n]}"
        );

        assert_eq!(
            minify("function f(a,b){return Array(a,b)}"),
            "function f(a,b){return[a,b]}"
        );

        assert_eq!(
            minify("function f(a,b){return new Array(a,b)}"),
            "function f(a,b){return[a,b]}"
        );

        assert_eq!(
            minify("function f(){return Array(1)}"),
            "function f(){return Array(1)}"
        );

        assert_eq!(
            minify("function f(){return new Array(1)}"),
            "function f(){return Array(1)}"
        );

        assert_eq!(
            minify("function f(x){return Array(x)}"),
            "function f(x){return Array(x)}"
        );

        assert_eq!(
            minify("function f(x){return Array(...x)}"),
            "function f(x){return Array(...x)}"
        );

        assert_eq!(
            minify("function f(a,x){return Array(a,...x)}"),
            "function f(a,x){return Array(a,...x)}"
        );

        assert_eq!(
            minify("function f(){return Array?.(0)}"),
            "function f(){return Array?.(0)}"
        );

        assert_eq!(
            minify("function f(Array){return new Array(0)}"),
            "function f(Array){return new Array(0)}"
        );

        assert_eq!(
            minify("Array=custom;function f(){return new Array(0)}"),
            "function f(){return new Array(0)}Array=custom;"
        );

        assert_eq!(
            minify_script("function f(){eval(s);return new Array(0)}"),
            "function f(){return eval(s),new Array(0)}"
        );

        assert_eq!(
            minify_with(
                "function f(){return new Array(0)}",
                SourceType::Module,
                no_pristine(),
            ),
            "function f(){return new Array(0)}"
        );
    }

    #[test]
    fn empty_object_literals() {
        assert_eq!(
            minify("function f(){return Object()}"),
            "function f(){return{}}"
        );

        assert_eq!(
            minify("function f(){return new Object()}"),
            "function f(){return{}}"
        );

        assert_eq!(
            minify("function f(){return Object(null)}"),
            "function f(){return{}}"
        );

        assert_eq!(
            minify("function f(){return new Object(void 0)}"),
            "function f(){return{}}"
        );

        assert_eq!(
            minify("const f=()=>Object();use(f)"),
            "let f=()=>({});use(f);"
        );

        assert_eq!(
            minify("function f(x){return Object(x)}"),
            "function f(x){return Object(x)}"
        );

        assert_eq!(
            minify("function f(){return Object(1)}"),
            "function f(){return Object(1)}"
        );

        assert_eq!(
            minify("function f(Object){return Object()}"),
            "function f(Object){return Object()}"
        );

        assert_eq!(
            minify_with(
                "function f(){return new Object()}",
                SourceType::Module,
                no_pristine(),
            ),
            "function f(){return new Object}"
        );
    }

    #[test]
    fn primitive_wrapper_calls() {
        assert_eq!(
            minify("function f(){return Boolean()}"),
            "function f(){return!1}"
        );

        assert_eq!(
            minify("function f(x){return Boolean(x)}"),
            "function f(x){return!!x}"
        );

        assert_eq!(
            minify("function f(x){if(Boolean(x))g()}"),
            "function f(x){x&&g()}"
        );

        assert_eq!(
            minify("function f(x){return !Boolean(x)}"),
            "function f(x){return!x}"
        );

        assert_eq!(
            minify("function f(a,b){return Boolean(a==b)}"),
            "function f(a,b){return a==b}"
        );

        assert_eq!(
            minify("function f(a,b){return Boolean(a&&!b)}"),
            "function f(a,b){return!!a&&!b}"
        );

        assert_eq!(
            minify("function f(x){Boolean(x);return 1}"),
            "function f(x){return 1}"
        );

        assert_eq!(
            minify("function f(x){const a=Boolean(x);return 1}"),
            "function f(x){return 1}"
        );

        assert_eq!(
            minify("function f(x){return new Boolean(x)}"),
            "function f(x){return new Boolean(x)}"
        );

        assert_eq!(
            minify("function f(x,y){return Boolean(x,y)}"),
            "function f(x,y){return Boolean(x,y)}"
        );

        assert_eq!(
            minify("function f(Boolean,x){return Boolean(x)}"),
            "function f(Boolean,x){return Boolean(x)}"
        );

        assert_eq!(
            minify("function f(){return Number()}"),
            "function f(){return 0}"
        );

        assert_eq!(
            minify("function f(){return Number(\"42\")}"),
            "function f(){return 42}"
        );

        assert_eq!(
            minify("function f(x){return Number(x|0)}"),
            "function f(x){return x|0}"
        );

        assert_eq!(
            minify("function f(x){return Number(x+\"\")}"),
            "function f(x){return+(x+\"\")}"
        );

        assert_eq!(
            minify("function f(x){return Number(x)}"),
            "function f(x){return Number(x)}"
        );

        assert_eq!(
            minify("function f(x){return new Number(x)}"),
            "function f(x){return new Number(x)}"
        );

        assert_eq!(
            minify("function f(){return String()}"),
            "function f(){return\"\"}"
        );

        assert_eq!(
            minify("function f(){return String(42)}"),
            "function f(){return\"42\"}"
        );

        assert_eq!(
            minify("function f(x){return String(typeof x)}"),
            "function f(x){return typeof x}"
        );

        assert_eq!(
            minify("function f(a){return String(a-1)}"),
            "function f(a){return\"\"+(a-1)}"
        );

        assert_eq!(
            minify("function f(a,b){return String(a-b)}"),
            "function f(a,b){return String(a-b)}"
        );

        assert_eq!(
            minify("function f(x){return String(x)}"),
            "function f(x){return String(x)}"
        );

        assert_eq!(
            minify("function f(x){return new String(x)}"),
            "function f(x){return new String(x)}"
        );

        assert_eq!(
            minify_with(
                "function f(x){return Boolean(x)}",
                SourceType::Module,
                no_pristine(),
            ),
            "function f(x){return Boolean(x)}"
        );
    }

    #[test]
    fn global_numeric_and_number_static_calls() {
        let es5 = CompressOptions {
            target: 5,
            ..CompressOptions::default()
        };

        assert_eq!(minify("function f(){return isNaN()}"), "function f(){return!0}");

        assert_eq!(minify("function f(){return isNaN('abc')}"), "function f(){return!0}");

        assert_eq!(minify("function f(){return isNaN('42')}"), "function f(){return!1}");

        assert_eq!(minify("function f(){return isNaN(1n)}"), "function f(){return isNaN(1n)}");

        assert_eq!(minify("function f(){return isFinite()}"), "function f(){return!1}");

        assert_eq!(minify("function f(){return isFinite('1e5')}"), "function f(){return!0}");

        assert_eq!(minify("function f(){return isFinite(1/0)}"), "function f(){return!1}");

        assert_eq!(minify("function f(){return parseInt('42px')}"), "function f(){return 42}");

        assert_eq!(minify("function f(){return parseInt('0x10')}"), "function f(){return 16}");

        assert_eq!(minify("function f(){return parseInt('0x10',10)}"), "function f(){return 0}");

        assert_eq!(minify("function f(){return parseInt('0x10',16)}"), "function f(){return 16}");

        assert_eq!(minify("function f(){return parseInt('010')}"), "function f(){return 10}");

        assert_eq!(minify("function f(){return parseInt('-0')}"), "function f(){return-0}");

        assert_eq!(minify("function f(){return parseInt('10',1)}"), "function f(){return 0/0}");

        assert_eq!(minify("function f(){return parseInt('10',37)}"), "function f(){return 0/0}");

        assert_eq!(minify("function f(){return parseInt(1e21)}"), "function f(){return 1}");

        assert_eq!(
            minify("function f(){return parseInt('99999999999999999999')}"),
            "function f(){return parseInt(\"99999999999999999999\")}"
        );

        assert_eq!(minify("function f(){return parseFloat(' 3.14px')}"), "function f(){return 3.14}");

        assert_eq!(minify("function f(){return parseFloat('0x10')}"), "function f(){return 0}");

        assert_eq!(minify("function f(){return parseFloat('1e')}"), "function f(){return 1}");

        assert_eq!(minify("function f(){return parseFloat('.5e2')}"), "function f(){return 50}");

        assert_eq!(minify("function f(){return parseFloat('-Infinity!')}"), "function f(){return-1/0}");

        assert_eq!(minify("function f(){return parseFloat('.')}"), "function f(){return 0/0}");

        assert_eq!(minify("function f(){return Number.isNaN(0/0)}"), "function f(){return!0}");

        assert_eq!(minify("function f(){return Number.isNaN('NaN')}"), "function f(){return!1}");

        assert_eq!(minify("function f(){return Number.isNaN(1n)}"), "function f(){return!1}");

        assert_eq!(minify("function f(){return Number.isFinite(42)}"), "function f(){return!0}");

        assert_eq!(minify("function f(){return Number.isFinite('42')}"), "function f(){return!1}");

        assert_eq!(minify("function f(){return Number.isInteger(4.0)}"), "function f(){return!0}");

        assert_eq!(minify("function f(){return Number.isInteger(4.5)}"), "function f(){return!1}");

        assert_eq!(
            minify("function f(){return Number.isSafeInteger(9007199254740991)}"),
            "function f(){return!0}"
        );

        assert_eq!(
            minify("function f(){return Number.isSafeInteger(9007199254740992)}"),
            "function f(){return!1}"
        );

        assert_eq!(minify("function f(){return Number.parseInt('ff',16)}"), "function f(){return 255}");

        assert_eq!(minify("function f(){return Number.parseFloat('-0.5')}"), "function f(){return-.5}");

        assert_eq!(
            minify_with("function f(){return Number.isNaN(0/0)}", SourceType::Module, es5),
            "function f(){return Number.isNaN(0/0)}"
        );

        assert_eq!(
            minify("Number.isNaN=x;function f(){return Number.isNaN(0/0)}"),
            "function f(){return Number.isNaN(0/0)}Number.isNaN=x;"
        );

        assert_eq!(
            minify("function f(parseInt){return parseInt('10')}"),
            "function f(parseInt){return parseInt(\"10\")}"
        );
    }
}
