//! Simplifies calls and `new` expressions on standard global constructors
//! (`pristine_globals`) and folds constant builtin calls (`evaluate`).
//!
//! Drops redundant `new` on `Object`, `Array`, `Function`, `Error` subclasses,
//! and `RegExp`; replaces empty or safe `Array(...)` calls with array literals
//! and empty `Object()` calls with `{}`; shortens `Boolean(...)`, `Number(...)`,
//! and `String(...)` conversions; omits zero-length arguments on typed array
//! constructors; unwraps `Object(expr)(...)` indirect calls; and folds constant
//! `RegExp` calls, global numeric functions (`isNaN`, `isFinite`, `parseInt`,
//! `parseFloat`), and ES2015+ `Number.*` static methods.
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
    IdentifierReference, MemberExpression, NewExpression, NodeId, SetSpan, Span, SubRange,
    UnaryOperator,
};

use super::{
    Compressor,
    booleans::Context,
    calls, dead_code, quoted_length,
    types::{PrimitiveType, primitive_type},
    unbound_value,
    value::{self, Value, has_spread, skip_parentheses},
};
use crate::id_set::IdSet;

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
pub(super) const STRING: usize = 26;

/// Global numeric functions that are not constructors (`new` is never dropped).
const IS_NAN: usize = 27;
const IS_FINITE: usize = 28;
const PARSE_INT: usize = 29;
const PARSE_FLOAT: usize = 30;

/// Bitmask of global numeric functions in [`constructor_index`].
pub(super) const NUMERIC_GLOBALS_MASK: u32 =
    (1 << IS_NAN) | (1 << IS_FINITE) | (1 << PARSE_INT) | (1 << PARSE_FLOAT);

/// Returns the [`constructor_index`] bit for a global numeric function if
/// `name` matches one, or `0` otherwise.
#[inline]
pub(super) fn numeric_global_bit(name: &[u8]) -> u32 {
    match name {
        b"isNaN" => 1 << IS_NAN,
        b"isFinite" => 1 << IS_FINITE,
        b"parseInt" => 1 << PARSE_INT,
        b"parseFloat" => 1 << PARSE_FLOAT,
        _ => 0,
    }
}

/// Whether `name` names a global keyed collection constructor: `Map`, `Set`,
/// `WeakMap`, or `WeakSet`. Without arguments, these ES2015 constructors run
/// no user code and cannot throw.
#[inline]
pub(super) fn is_collection(name: &[u8]) -> bool {
    matches!(name, b"Map" | b"Set" | b"WeakMap" | b"WeakSet")
}

/// Whether `new` creates an empty collection with a global constructor that
/// [`is_collection`] accepts and whose read is in `collections`, which has no
/// side effects; see `Candidates::collections`.
#[inline]
pub(super) fn creates_empty_collection(
    ast: &Ast<'_>,
    new: NewExpression,
    collections: &IdSet<NodeId>,
) -> bool {
    new.arguments(ast).is_empty()
        && collections.contains(skip_parentheses(ast, new.callee(ast)).node_id())
}

/// Returns `a` for `Object.keys(a)` and `Object.keys(a).length`, where
/// `Object` is the global constructor and the program does not modify it; see
/// `Collapse::namespaces`.
///
/// Listing the keys of an ordinary object, such as an object literal, runs no
/// user code and cannot throw.
#[inline]
pub(super) fn listed_object(ast: &Ast<'_>, expr: Expr, namespaces: &IdSet<NodeId>) -> Option<Expr> {
    if namespaces.is_known_empty() {
        return None;
    }
    let mut expr = skip_parentheses(ast, expr);
    if let ExprData::MemberExpression(member) = ast.expr_data(expr)
        && calls::property_name(ast, member) == Some("length")
    {
        expr = skip_parentheses(ast, member.object(ast));
    }
    let ExprData::CallExpression(call) = ast.expr_data(expr) else {
        return None;
    };
    let ExprData::MemberExpression(callee) = ast.expr_data(skip_parentheses(ast, call.callee(ast)))
    else {
        return None;
    };
    let object = skip_parentheses(ast, callee.object(ast));
    if calls::property_name(ast, callee) != Some("keys")
        || !namespaces.contains(object.node_id())
        || !matches!(ast.expr_data(object), ExprData::IdentifierReference(reference)
            if ast.get_utf8(reference.name(ast)) == "Object")
    {
        return None;
    }
    let arguments = call.arguments(ast);
    if arguments.len() != 1 {
        return None;
    }
    match ast.argument_data(arguments.get_node(ast, 0)?) {
        ArgumentData::Expr(argument) => Some(skip_parentheses(ast, argument)),
        ArgumentData::SpreadElement(_) => None,
    }
}

/// Whether `expr` creates an ordinary object or an array.
#[inline]
pub(super) fn is_object_literal(ast: &Ast<'_>, expr: Expr) -> bool {
    matches!(
        ast.expr_data(expr),
        ExprData::ObjectExpression(_) | ExprData::ArrayExpression(_)
    )
}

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
        let name = ident.name(ast);
        if name.len() < 5 || !self.candidates.constructors.contains(callee.node_id()) {
            return None;
        }
        constructor_index(ast.get_utf8(name).as_bytes())
    }

    #[inline]
    fn is_object_constructor(&self, ast: &Ast<'_>, callee: Expr) -> bool {
        let callee = skip_parentheses(ast, callee);
        let ExprData::IdentifierReference(ident) = ast.expr_data(callee) else {
            return false;
        };
        let name = ident.name(ast);
        name.len() == 6
            && self.candidates.constructors.contains(callee.node_id())
            && ast.get_utf8(name) == "Object"
    }

    /// See [`creates_empty_collection`].
    #[inline]
    pub(super) fn creates_empty_collection(&self, ast: &Ast<'_>, new: NewExpression) -> bool {
        creates_empty_collection(ast, new, &self.candidates.collections)
    }

    /// The object literal whose keys `expr` lists, which is its only side
    /// effect; see [`listed_object`].
    #[inline]
    pub(super) fn listed_literal(&self, ast: &Ast<'_>, expr: Expr) -> Option<Expr> {
        listed_object(ast, expr, &self.candidates.collapse.namespaces)
            .filter(|&object| is_object_literal(ast, object))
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
        if index == REGEXP {
            if self.options.evaluate
                && new.type_arguments(ast).is_none()
                && let Some(regex) =
                    self.fold_regexp_literal(ast, node.span(ast), new.arguments(ast), true)
            {
                return Some(regex);
            }
            if !regexp_arguments(ast, new) {
                return None;
            }
        }
        let span = node.span(ast);
        map_callee_to_new(ast, callee, span);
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
            b"RegExp" if self.options.evaluate => {
                self.fold_regexp_literal(ast, span, arguments, false)
            }
            b"isNaN" if self.options.evaluate => self.fold_is_nan(ast, span, arguments),
            b"isFinite" if self.options.evaluate => self.fold_is_finite(ast, span, arguments),
            b"parseInt" if self.options.evaluate => self.fold_parse_int(ast, span, arguments),
            b"parseFloat" if self.options.evaluate => self.fold_parse_float(ast, span, arguments),
            _ => None,
        }
    }

    /// Compresses a non-optional call whose callee is a non-optional member
    /// expression (`Math.*`, `String.fromCharCode`/`fromCodePoint`, `Number.*`,
    /// `"str".*`, `` `tpl`.concat ``, `[...].join`).
    #[inline(never)]
    pub(super) fn compress_member_call(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        member: MemberExpression,
    ) -> Option<Expr> {
        let mut receiver = member.object(ast);
        let mut receiver_data = ast.expr_data(receiver);
        if let ExprData::ParenthesizedExpression(_) = receiver_data {
            receiver = skip_parentheses(ast, receiver);
            receiver_data = ast.expr_data(receiver);
        }
        match receiver_data {
            ExprData::IdentifierReference(ident) => {
                let name = ident.name(ast);
                match name.len() {
                    4 if self.candidates.has_math_reads
                        && self.candidates.math_reads.contains(receiver.node_id()) =>
                    {
                        self.compress_math_member_call(ast, node, call, member)
                    }
                    6 if self.options.evaluate
                        && (self.candidates.string_static_safe
                            || (self.options.target >= 2015
                                && self.candidates.number_static_safe))
                        && self.candidates.constructors.contains(receiver.node_id()) =>
                    {
                        match ast.get_utf8(name) {
                            "String" if self.candidates.string_static_safe => {
                                self.compress_string_static_call(ast, node, call, member)
                            }
                            "Number"
                                if self.options.target >= 2015
                                    && self.candidates.number_static_safe
                                    && call.type_arguments(ast).is_none() =>
                            {
                                self.compress_number_static_member_call(ast, node, call, member)
                            }
                            _ => None,
                        }
                    }
                    _ => None,
                }
            }
            ExprData::StringLiteral(literal)
                if self.options.evaluate && !self.candidates.string_prototype_used =>
            {
                self.compress_string_literal_call(ast, node, call, member, receiver, literal)
            }
            ExprData::TemplateLiteral(_)
                if self.options.evaluate
                    && self.options.target >= 2015
                    && !self.candidates.string_prototype_used =>
            {
                self.compress_template_concat_call(ast, node, call, member, receiver)
            }
            ExprData::ArrayExpression(array)
                if self.options.evaluate && !self.candidates.array_prototype_used =>
            {
                self.compress_array_join_member(ast, node, call, member, array)
            }
            _ => None,
        }
    }

    /// Folds constant calls to `Number.isNaN`, `Number.isFinite`,
    /// `Number.isInteger`, `Number.isSafeInteger`, `Number.parseInt`, and
    /// `Number.parseFloat` when `Number` is unshadowed and unmodified.
    #[inline(never)]
    pub(super) fn compress_number_static_member_call(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        member: MemberExpression,
    ) -> Option<Expr> {
        let method = calls::property_name(ast, member)?;
        let span = node.span(ast);
        let arguments = call.arguments(ast);
        match method {
            "isNaN" => self.fold_number_predicate(ast, span, arguments, f64::is_nan),
            "isFinite" => self.fold_number_predicate(ast, span, arguments, f64::is_finite),
            "isInteger" => self
                .fold_number_predicate(ast, span, arguments, |n| n.is_finite() && n.fract() == 0.0),
            "isSafeInteger" => self.fold_number_predicate(ast, span, arguments, |n| {
                n.is_finite() && n.fract() == 0.0 && n.abs() <= MAX_SAFE_INTEGER
            }),
            "parseInt" => self.fold_parse_int(ast, span, arguments),
            "parseFloat" => self.fold_parse_float(ast, span, arguments),
            _ => None,
        }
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
        let ArgumentData::Expr(first_expr) = ast.argument_data(ast.get_node_in_sub_range(first_id))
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
        let ArgumentData::Expr(first_expr) = ast.argument_data(ast.get_node_in_sub_range(first_id))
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

    fn fold_regexp_literal(
        &self,
        ast: &mut Ast<'_>,
        span: Span,
        arguments: SubRange<Argument>,
        is_new: bool,
    ) -> Option<Expr> {
        if arguments.len() > 2 {
            return None;
        }
        let mut iter = arguments.iter();
        let mut orig_cost = if is_new {
            "new RegExp()".len()
        } else {
            "RegExp()".len()
        };
        let pattern = match iter.next() {
            None => "",
            Some(id) => {
                let ArgumentData::Expr(expr) = ast.argument_data(ast.get_node_in_sub_range(id))
                else {
                    return None;
                };
                match Value::of(ast, expr)? {
                    Value::Undefined => {
                        orig_cost += "void 0".len();
                        ""
                    }
                    Value::String(text) => {
                        orig_cost += quoted_length(text);
                        text.as_str()?
                    }
                    _ => return None,
                }
            }
        };
        let flags = match iter.next() {
            None => "",
            Some(id) => {
                let ArgumentData::Expr(expr) = ast.argument_data(ast.get_node_in_sub_range(id))
                else {
                    return None;
                };
                orig_cost += 1; // comma
                match Value::of(ast, expr)? {
                    Value::Undefined => {
                        orig_cost += "void 0".len();
                        ""
                    }
                    Value::String(text) => {
                        orig_cost += quoted_length(text);
                        text.as_str()?
                    }
                    _ => return None,
                }
            }
        };
        if !valid_regexp_flags(flags, self.options.target) {
            return None;
        }
        let escaped = validate_and_escape_regexp(pattern)?;
        let literal_len = 2 + escaped.len() + flags.len();
        if literal_len > orig_cost {
            return None;
        }
        let pat = ast.add_utf8(&escaped);
        let flg = ast.add_utf8(flags);
        Some(ast.expr_reg_exp_literal(span, pat, flg))
    }
}

/// Validates `RegExp` flags for uniqueness and ECMAScript target support.
/// Excludes `u` and `v` modes, which enforce stricter Unicode pattern syntax.
fn valid_regexp_flags(flags: &str, target: u16) -> bool {
    let mut seen = 0u32;
    for b in flags.bytes() {
        let bit = match b {
            b'g' => 1 << 0,
            b'i' => 1 << 1,
            b'm' => 1 << 2,
            b'y' if target >= 2015 => 1 << 3,
            b's' if target >= 2018 => 1 << 4,
            b'd' if target >= 2022 => 1 << 5,
            _ => return false,
        };
        if seen & bit != 0 {
            return false;
        }
        seen |= bit;
    }
    true
}

/// Strictly validates an ES5 regular expression pattern and escapes `/` and
/// line terminators for emission as a `RegExpLiteral`.
///
/// Rejects Annex B quirks, ES2018+ lookbehinds/named groups/Unicode property
/// escapes, and ambiguous octal escapes so a runtime `SyntaxError` is never
/// turned into a parse-time error.
fn validate_and_escape_regexp(pattern: &str) -> Option<String> {
    if pattern.is_empty() {
        return Some("(?:)".to_owned());
    }
    let mut parser = RegExpValidator {
        src: pattern,
        bytes: pattern.as_bytes(),
        pos: 0,
        out: String::with_capacity(pattern.len()),
        captures: 0,
        max_backref: 0,
        depth: 0,
    };
    parser.parse_disjunction()?;
    if parser.pos != parser.bytes.len() || parser.max_backref > parser.captures {
        return None;
    }
    Some(parser.out)
}

struct RegExpValidator<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    out: String,
    captures: u32,
    max_backref: u32,
    depth: u32,
}

impl<'a> RegExpValidator<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn parse_disjunction(&mut self) -> Option<()> {
        if self.depth >= 64 {
            return None;
        }
        self.depth += 1;
        self.parse_alternative()?;
        while self.peek() == Some(b'|') {
            self.pos += 1;
            self.out.push('|');
            self.parse_alternative()?;
        }
        self.depth -= 1;
        Some(())
    }

    fn parse_alternative(&mut self) -> Option<()> {
        while let Some(b) = self.peek() {
            if matches!(b, b'|' | b')') {
                break;
            }
            self.parse_term()?;
        }
        Some(())
    }

    fn parse_term(&mut self) -> Option<()> {
        match self.peek()? {
            b'^' | b'$' => {
                self.out.push(self.bytes[self.pos] as char);
                self.pos += 1;
                Some(())
            }
            b'\\' => {
                if matches!(self.bytes.get(self.pos + 1), Some(b'b' | b'B')) {
                    self.out.push('\\');
                    self.out.push(self.bytes[self.pos + 1] as char);
                    self.pos += 2;
                    return Some(());
                }
                self.parse_atom_escape()?;
                self.parse_optional_quantifier()
            }
            b'(' => {
                self.pos += 1;
                self.out.push('(');
                let is_assertion = if self.peek() == Some(b'?') {
                    self.pos += 1;
                    self.out.push('?');
                    match self.peek()? {
                        b':' => {
                            self.pos += 1;
                            self.out.push(':');
                            false
                        }
                        b'=' | b'!' => {
                            self.out.push(self.bytes[self.pos] as char);
                            self.pos += 1;
                            true
                        }
                        _ => return None,
                    }
                } else {
                    self.captures += 1;
                    false
                };
                self.parse_disjunction()?;
                if self.peek() != Some(b')') {
                    return None;
                }
                self.pos += 1;
                self.out.push(')');
                if is_assertion {
                    Some(())
                } else {
                    self.parse_optional_quantifier()
                }
            }
            b'[' => {
                self.parse_char_class()?;
                self.parse_optional_quantifier()
            }
            b'.' => {
                self.pos += 1;
                self.out.push('.');
                self.parse_optional_quantifier()
            }
            b'*' | b'+' | b'?' | b'{' | b'}' | b']' => None,
            b'/' => {
                self.pos += 1;
                self.out.push_str("\\/");
                self.parse_optional_quantifier()
            }
            _ => {
                self.push_char()?;
                self.parse_optional_quantifier()
            }
        }
    }

    fn parse_optional_quantifier(&mut self) -> Option<()> {
        match self.peek() {
            Some(b'*' | b'+' | b'?') => {
                self.out.push(self.bytes[self.pos] as char);
                self.pos += 1;
            }
            Some(b'{') => {
                self.pos += 1;
                self.out.push('{');
                let min = self.parse_decimal()?;
                if self.peek() == Some(b',') {
                    self.pos += 1;
                    self.out.push(',');
                    if self.peek().is_some_and(|b| b.is_ascii_digit()) {
                        let max = self.parse_decimal()?;
                        if max < min {
                            return None;
                        }
                    }
                }
                if self.peek() != Some(b'}') {
                    return None;
                }
                self.pos += 1;
                self.out.push('}');
            }
            _ => return Some(()),
        }
        if self.peek() == Some(b'?') {
            self.pos += 1;
            self.out.push('?');
        }
        // Reject stacked quantifiers like `a++` or `a*?+`.
        if matches!(self.peek(), Some(b'*' | b'+' | b'?' | b'{')) {
            return None;
        }
        Some(())
    }

    fn parse_decimal(&mut self) -> Option<u64> {
        let start = self.pos;
        let mut value: u64 = 0;
        while let Some(b) = self.peek() {
            if !b.is_ascii_digit() {
                break;
            }
            self.pos += 1;
            self.out.push(b as char);
            value = value.checked_mul(10)?.checked_add(u64::from(b - b'0'))?;
        }
        (self.pos > start).then_some(value)
    }

    fn parse_atom_escape(&mut self) -> Option<()> {
        self.pos += 1; // consume '\'
        let next = self.peek()?;
        match next {
            b'd' | b'D' | b's' | b'S' | b'w' | b'W' | b'f' | b'n' | b'r' | b't' | b'v' | b'^'
            | b'$' | b'\\' | b'.' | b'*' | b'+' | b'?' | b'(' | b')' | b'[' | b']' | b'{'
            | b'}' | b'|' | b'/' => {
                self.pos += 1;
                self.out.push('\\');
                self.out.push(next as char);
                Some(())
            }
            b'0' => {
                if self.bytes.get(self.pos + 1).is_some_and(u8::is_ascii_digit) {
                    return None;
                }
                self.pos += 1;
                self.out.push_str("\\0");
                Some(())
            }
            b'1'..=b'9' => {
                if self.bytes.get(self.pos + 1).is_some_and(u8::is_ascii_digit) {
                    return None;
                }
                self.pos += 1;
                self.out.push('\\');
                self.out.push(next as char);
                self.max_backref = self.max_backref.max(u32::from(next - b'0'));
                Some(())
            }
            b'c' => {
                let ctrl = *self.bytes.get(self.pos + 1)?;
                if !ctrl.is_ascii_alphabetic() {
                    return None;
                }
                self.pos += 2;
                self.out.push_str("\\c");
                self.out.push(ctrl as char);
                Some(())
            }
            b'x' => self.parse_hex_escape(2, 'x').map(|_| ()),
            b'u' => self.parse_hex_escape(4, 'u').map(|_| ()),
            _ => None,
        }
    }

    fn parse_hex_escape(&mut self, digits: usize, prefix: char) -> Option<u32> {
        let start = self.pos + 1;
        let end = start + digits;
        let slice = self.bytes.get(start..end)?;
        let mut value = 0u32;
        for &b in slice {
            let d = match b {
                b'0'..=b'9' => u32::from(b - b'0'),
                b'a'..=b'f' => u32::from(b - b'a' + 10),
                b'A'..=b'F' => u32::from(b - b'A' + 10),
                _ => return None,
            };
            value = (value << 4) | d;
        }
        self.pos = end;
        self.out.push('\\');
        self.out.push(prefix);
        self.out.push_str(std::str::from_utf8(slice).ok()?);
        Some(value)
    }

    fn parse_char_class(&mut self) -> Option<()> {
        self.pos += 1; // consume '['
        self.out.push('[');
        if self.peek() == Some(b'^') {
            self.pos += 1;
            self.out.push('^');
        }
        // Track whether the previous item was a single code unit that can start
        // a range `a-b`, or a shorthand class (`\d`, `\s`, `\w`, etc.).
        enum Prev {
            None,
            Char(u32),
            Class,
        }
        let mut prev = Prev::None;
        while let Some(b) = self.peek() {
            if b == b']' {
                self.pos += 1;
                self.out.push(']');
                return Some(());
            }
            if b == b'-'
                && !matches!(prev, Prev::None)
                && self.bytes.get(self.pos + 1) != Some(&b']')
            {
                let Prev::Char(lo) = prev else {
                    return None;
                };
                self.pos += 1;
                self.out.push('-');
                let hi = self.parse_class_atom()?.ok()?;
                if lo > hi {
                    return None;
                }
                prev = Prev::None;
                continue;
            }
            prev = match self.parse_class_atom()? {
                Ok(ch) => Prev::Char(ch),
                Err(()) => Prev::Class,
            };
        }
        None
    }

    /// Parses one atom inside `[...]`. Returns `Ok(code_unit)` for a single
    /// character or `Err(())` for a shorthand character class (`\d`, `\s`, `\w`).
    fn parse_class_atom(&mut self) -> Option<Result<u32, ()>> {
        if self.peek()? == b'\\' {
            self.pos += 1;
            let next = self.peek()?;
            return match next {
                b'd' | b'D' | b's' | b'S' | b'w' | b'W' => {
                    self.pos += 1;
                    self.out.push('\\');
                    self.out.push(next as char);
                    Some(Err(()))
                }
                b'b' => {
                    self.pos += 1;
                    self.out.push_str("\\b");
                    Some(Ok(0x08))
                }
                b'f' => {
                    self.pos += 1;
                    self.out.push_str("\\f");
                    Some(Ok(0x0C))
                }
                b'n' => {
                    self.pos += 1;
                    self.out.push_str("\\n");
                    Some(Ok(0x0A))
                }
                b'r' => {
                    self.pos += 1;
                    self.out.push_str("\\r");
                    Some(Ok(0x0D))
                }
                b't' => {
                    self.pos += 1;
                    self.out.push_str("\\t");
                    Some(Ok(0x09))
                }
                b'v' => {
                    self.pos += 1;
                    self.out.push_str("\\v");
                    Some(Ok(0x0B))
                }
                b'0' => {
                    if self.bytes.get(self.pos + 1).is_some_and(u8::is_ascii_digit) {
                        return None;
                    }
                    self.pos += 1;
                    self.out.push_str("\\0");
                    Some(Ok(0))
                }
                b'c' => {
                    let ctrl = *self.bytes.get(self.pos + 1)?;
                    if !ctrl.is_ascii_alphabetic() {
                        return None;
                    }
                    self.pos += 2;
                    self.out.push_str("\\c");
                    self.out.push(ctrl as char);
                    Some(Ok(u32::from(ctrl % 32)))
                }
                b'x' => self.parse_hex_escape(2, 'x').map(Ok),
                b'u' => self.parse_hex_escape(4, 'u').map(Ok),
                b'^' | b'$' | b'\\' | b'.' | b'*' | b'+' | b'?' | b'(' | b')' | b'[' | b']'
                | b'{' | b'}' | b'|' | b'/' | b'-' => {
                    self.pos += 1;
                    self.out.push('\\');
                    self.out.push(next as char);
                    Some(Ok(u32::from(next)))
                }
                _ => None,
            };
        }
        let ch = self.push_char()?;
        // Non-BMP code points span two UTF-16 code units in non-unicode mode.
        if ch as u32 > 0xFFFF {
            return None;
        }
        Some(Ok(ch as u32))
    }

    fn push_char(&mut self) -> Option<char> {
        let rest = self.src.get(self.pos..)?;
        let ch = rest.chars().next()?;
        self.pos += ch.len_utf8();
        match ch {
            '\n' => self.out.push_str("\\n"),
            '\r' => self.out.push_str("\\r"),
            '\u{2028}' => self.out.push_str("\\u2028"),
            '\u{2029}' => self.out.push_str("\\u2029"),
            _ => self.out.push(ch),
        }
        Some(ch)
    }
}

/// Extends the span of the constructor identifier of `new Callee(...)` to the
/// start of `new_span`, the span of the `new` expression.
///
/// The call that replaces the `new` expression starts at the original `new`,
/// but the code generator maps it through its callee. Stack traces report a
/// call with an identifier callee at the callee, so without this the source map
/// points to the identifier after `new`. The identifier keeps its name, so the
/// segment keeps the original name.
fn map_callee_to_new(ast: &mut Ast<'_>, callee: Expr, new_span: Span) {
    let callee = skip_parentheses(ast, callee);
    let span = callee.span(ast);
    if !new_span.is_dummy() && !span.is_dummy() && new_span.start < span.start {
        callee.set_span(ast, Span::new(new_span.start, span.end));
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
            if has_spread(ast, arguments) {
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
    use swc_next_ecma_ast::SourceType;

    use super::super::tests::{minify_compress_once, minify_compress_source};
    use crate::CompressOptions;

    fn minify_with(source: &str, source_type: SourceType, compress: CompressOptions) -> String {
        minify_compress_once(source, source_type, compress, false)
    }

    fn minify(source: &str) -> String {
        minify_compress_source(source, SourceType::Script, CompressOptions::default())
    }

    fn minify_script(source: &str) -> String {
        minify_compress_source(source, SourceType::Script, CompressOptions::default())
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
                SourceType::Script,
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
                SourceType::Script,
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

        assert_eq!(minify("const a=new Array(0);use(a)"), "const a=[];use(a);");

        assert_eq!(minify("const a=Array(0);use(a)"), "const a=[];use(a);");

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
                SourceType::Script,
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
            "const f=()=>({});use(f);"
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
                SourceType::Script,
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
                SourceType::Script,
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

        assert_eq!(
            minify("function f(){return isNaN()}"),
            "function f(){return!0}"
        );

        assert_eq!(
            minify("function f(){return isNaN('abc')}"),
            "function f(){return!0}"
        );

        assert_eq!(
            minify("function f(){return isNaN('42')}"),
            "function f(){return!1}"
        );

        assert_eq!(
            minify("function f(){return isNaN(1n)}"),
            "function f(){return isNaN(1n)}"
        );

        assert_eq!(
            minify("function f(){return isFinite()}"),
            "function f(){return!1}"
        );

        assert_eq!(
            minify("function f(){return isFinite('1e5')}"),
            "function f(){return!0}"
        );

        assert_eq!(
            minify("function f(){return isFinite(1/0)}"),
            "function f(){return!1}"
        );

        assert_eq!(
            minify("function f(){return parseInt('42px')}"),
            "function f(){return 42}"
        );

        assert_eq!(
            minify("function f(){return parseInt('0x10')}"),
            "function f(){return 16}"
        );

        assert_eq!(
            minify("function f(){return parseInt('0x10',10)}"),
            "function f(){return 0}"
        );

        assert_eq!(
            minify("function f(){return parseInt('0x10',16)}"),
            "function f(){return 16}"
        );

        assert_eq!(
            minify("function f(){return parseInt('010')}"),
            "function f(){return 10}"
        );

        assert_eq!(
            minify("function f(){return parseInt('-0')}"),
            "function f(){return-0}"
        );

        assert_eq!(
            minify("function f(){return parseInt('10',1)}"),
            "function f(){return 0/0}"
        );

        assert_eq!(
            minify("function f(){return parseInt('10',37)}"),
            "function f(){return 0/0}"
        );

        assert_eq!(
            minify("function f(){return parseInt(1e21)}"),
            "function f(){return 1}"
        );

        assert_eq!(
            minify("function f(){return parseInt('99999999999999999999')}"),
            "function f(){return parseInt(\"99999999999999999999\")}"
        );

        assert_eq!(
            minify("function f(){return parseFloat(' 3.14px')}"),
            "function f(){return 3.14}"
        );

        assert_eq!(
            minify("function f(){return parseFloat('0x10')}"),
            "function f(){return 0}"
        );

        assert_eq!(
            minify("function f(){return parseFloat('1e')}"),
            "function f(){return 1}"
        );

        assert_eq!(
            minify("function f(){return parseFloat('.5e2')}"),
            "function f(){return 50}"
        );

        assert_eq!(
            minify("function f(){return parseFloat('-Infinity!')}"),
            "function f(){return-1/0}"
        );

        assert_eq!(
            minify("function f(){return parseFloat('.')}"),
            "function f(){return 0/0}"
        );

        assert_eq!(
            minify("function f(){return Number.isNaN(0/0)}"),
            "function f(){return!0}"
        );

        assert_eq!(
            minify("function f(){return Number.isNaN('NaN')}"),
            "function f(){return!1}"
        );

        assert_eq!(
            minify("function f(){return Number.isNaN(1n)}"),
            "function f(){return!1}"
        );

        assert_eq!(
            minify("function f(){return Number.isFinite(42)}"),
            "function f(){return!0}"
        );

        assert_eq!(
            minify("function f(){return Number.isFinite('42')}"),
            "function f(){return!1}"
        );

        assert_eq!(
            minify("function f(){return Number.isInteger(4.0)}"),
            "function f(){return!0}"
        );

        assert_eq!(
            minify("function f(){return Number.isInteger(4.5)}"),
            "function f(){return!1}"
        );

        assert_eq!(
            minify("function f(){return Number.isSafeInteger(9007199254740991)}"),
            "function f(){return!0}"
        );

        assert_eq!(
            minify("function f(){return Number.isSafeInteger(9007199254740992)}"),
            "function f(){return!1}"
        );

        assert_eq!(
            minify("function f(){return Number.parseInt('ff',16)}"),
            "function f(){return 255}"
        );

        assert_eq!(
            minify("function f(){return Number.parseFloat('-0.5')}"),
            "function f(){return-.5}"
        );

        assert_eq!(
            minify_with(
                "function f(){return Number.isNaN(0/0)}",
                SourceType::Script,
                es5
            ),
            "function f(){return Number.isNaN(0/0)}"
        );

        assert_eq!(
            minify("Number.isNaN=x;function f(){return Number.isNaN(0/0)}"),
            "function f(){return Number.isNaN(0/0)}Number.isNaN=x;"
        );

        let input = "globalThis.Number.isNaN=()=>false;function f(){return Number.isNaN(0/0)}";
        assert_eq!(
            minify(input),
            "function f(){return Number.isNaN(0/0)}globalThis.Number.isNaN=()=>!1;"
        );

        let input = "const N=globalThis.Number;N.isNaN=x;function f(){return Number.isNaN(0/0)}";
        assert_eq!(
            minify(input),
            "function f(){return Number.isNaN(0/0)}const N=globalThis.Number;N.isNaN=x;"
        );

        let input = "function patch(N){N.isNaN=()=>false}patch(globalThis.Number);console.log(Number.isNaN(0/0))";
        assert_eq!(
            minify(input),
            "function patch(N){N.isNaN=()=>!1}patch(globalThis.Number),console.log(Number.isNaN(0/0));"
        );

        assert_eq!(
            minify("function f(parseInt){return parseInt('10')}"),
            "function f(parseInt){return parseInt(\"10\")}"
        );

        let input = "globalThis.isNaN=()=>false;function f(){return isNaN('abc')}";
        assert_eq!(
            minify(input),
            "function f(){return isNaN(\"abc\")}globalThis.isNaN=()=>!1;"
        );

        let input = "window['parseInt']=x;function f(){return parseInt('42')}";
        assert_eq!(
            minify(input),
            "function f(){return parseInt(\"42\")}window.parseInt=x;"
        );

        let input = "delete globalThis.isFinite;function f(){return isFinite(1)}";
        assert_eq!(
            minify(input),
            "function f(){return isFinite(1)}delete globalThis.isFinite;"
        );

        let input = "self.parseFloat=x;function f(){return parseFloat('1.5')}";
        assert_eq!(
            minify(input),
            "function f(){return parseFloat(\"1.5\")}self.parseFloat=x;"
        );
    }

    #[test]
    fn regexp_literals() {
        let es5 = CompressOptions {
            target: 5,
            ..CompressOptions::default()
        };
        let es2022 = CompressOptions {
            target: 2022,
            ..CompressOptions::default()
        };

        assert_eq!(
            minify("function f(){return new RegExp('foo','g')}"),
            "function f(){return/foo/g}"
        );

        assert_eq!(
            minify("function f(){return RegExp('foo','gi')}"),
            "function f(){return/foo/gi}"
        );

        assert_eq!(
            minify("function f(){return new RegExp()}"),
            "function f(){return/(?:)/}"
        );

        assert_eq!(
            minify("function f(){return RegExp('')}"),
            "function f(){return/(?:)/}"
        );

        assert_eq!(
            minify("function f(){return RegExp('a/b','i')}"),
            "function f(){return/a\\/b/i}"
        );

        assert_eq!(
            minify(r"function f(){return RegExp('a\\\\/b')}"),
            r"function f(){return/a\\\/b/}"
        );

        assert_eq!(
            minify(r"function f(){return RegExp('a\\/b')}"),
            r"function f(){return/a\/b/}"
        );

        assert_eq!(
            minify("function f(){return RegExp('a[a/b]c')}"),
            "function f(){return/a[a/b]c/}"
        );

        assert_eq!(
            minify("function f(){return RegExp('a\\nb')}"),
            "function f(){return/a\\nb/}"
        );

        assert_eq!(
            minify("function f(){return RegExp('(a)\\\\1')}"),
            "function f(){return/(a)\\1/}"
        );

        assert_eq!(
            minify("function f(){return RegExp('a\\\\1')}"),
            "function f(){return RegExp(\"a\\\\1\")}"
        );

        assert_eq!(
            minify("function f(){return RegExp('(?<=a)')}"),
            "function f(){return RegExp(\"(?<=a)\")}"
        );

        assert_eq!(
            minify("function f(){return RegExp('[')}"),
            "function f(){return RegExp(\"[\")}"
        );

        assert_eq!(
            minify("function f(){return RegExp('a','gg')}"),
            "function f(){return RegExp(\"a\",\"gg\")}"
        );

        assert_eq!(
            minify("function f(){return RegExp('a','u')}"),
            "function f(){return RegExp(\"a\",\"u\")}"
        );

        assert_eq!(
            minify_with(
                "function f(){return RegExp('a','s')}",
                SourceType::Script,
                es5.clone()
            ),
            "function f(){return RegExp(\"a\",\"s\")}"
        );

        assert_eq!(
            minify("function f(){return RegExp('a','s')}"),
            "function f(){return/a/s}"
        );

        assert_eq!(
            minify_with(
                "function f(){return RegExp('a','d')}",
                SourceType::Script,
                es2022
            ),
            "function f(){return/a/d}"
        );

        assert_eq!(
            minify("function f(){return RegExp('a','d')}"),
            "function f(){return RegExp(\"a\",\"d\")}"
        );

        assert_eq!(
            minify("function f(){return RegExp('a/b/c/d/e/f/g/h/i/j')}"),
            "function f(){return RegExp(\"a/b/c/d/e/f/g/h/i/j\")}"
        );

        assert_eq!(
            minify_with(
                "function f(){return new RegExp('a','g')}",
                SourceType::Script,
                no_pristine()
            ),
            "function f(){return new RegExp(\"a\",\"g\")}"
        );
    }
}
