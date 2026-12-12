//! Shortens static string, canonical integer, and constant computed property
//! keys (`properties`).
//!
//! ```js
//! // Before
//! obj["foo"];
//! obj["404"];
//! const x = { "bar": 1, "404": 2, ["baz"]: 3 };
//!
//! // After
//! obj.foo;
//! obj[404];
//! const x = { bar: 1, 404: 2, baz: 3 };
//! ```

use swc_next_allocator::{CloneIn, wtf8::Wtf8};
use swc_next_ecma_ast::{
    Ast, BindingProperty, Expr, ExprData, GetSpan, MemberExpression, MethodDefinition,
    ObjectProperty, PropertyDefinition, PropertyKey, PropertyKeyData, PropertyKind,
    TemplateLiteral,
};

use super::{quoted_length, template_quasi_length, value::skip_parentheses};

/// Largest integer represented exactly as an IEEE-754 double (`2^53 - 1`).
const MAX_SAFE_INTEGER: u64 = (1_u64 << 53) - 1;

/// Whether `name` is an ASCII identifier name. Reserved words are valid
/// property names.
fn is_ascii_identifier_name(name: &str) -> bool {
    let mut bytes = name.bytes();
    let Some(first) = bytes.next() else {
        return false;
    };
    (first.is_ascii_alphabetic() || matches!(first, b'_' | b'$'))
        && bytes.all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'$'))
}

/// Parses a canonical non-negative safe integer string (`"0"` or `[1-9][0-9]*`
/// up to `Number.MAX_SAFE_INTEGER`).
fn parse_canonical_integer(bytes: &[u8]) -> Option<u64> {
    match bytes {
        b"0" => Some(0),
        [first @ b'1'..=b'9', rest @ ..] => {
            let mut value = u64::from(*first - b'0');
            for &byte in rest {
                if !byte.is_ascii_digit() {
                    return None;
                }
                value = value.checked_mul(10)?.checked_add(u64::from(byte - b'0'))?;
                if value > MAX_SAFE_INTEGER {
                    return None;
                }
            }
            Some(value)
        }
        _ => None,
    }
}

enum ShortKey {
    ShortIdentifier { buf: [u8; 64], len: u8 },
    LongIdentifier(String),
    Integer(u64),
}

fn short_identifier(name: &str) -> ShortKey {
    if name.len() <= 64 {
        let mut buf = [0u8; 64];
        buf[..name.len()].copy_from_slice(name.as_bytes());
        ShortKey::ShortIdentifier {
            buf,
            len: name.len() as u8,
        }
    } else {
        ShortKey::LongIdentifier(name.to_owned())
    }
}

/// Extracts the cooked string and printed template length (including backticks)
/// of a no-expression template literal.
fn template_literal_string<'a>(
    ast: &'a Ast<'a>,
    template: TemplateLiteral,
) -> Option<(&'a Wtf8, usize)> {
    if !template.expressions(ast).is_empty() {
        return None;
    }
    let quasi = ast.get_node_in_sub_range(template.quasis(ast).iter().next()?);
    if quasi.is_cooked_undefined(ast) {
        return None;
    }
    let cooked = ast.get_wtf8(quasi.cooked(ast));
    Some((cooked, 2 + template_quasi_length(cooked)))
}

fn string_key_name<'a>(ast: &'a Ast<'a>, key: PropertyKey) -> Option<&'a str> {
    let PropertyKeyData::Expr(expr) = ast.property_key_data(key) else {
        return None;
    };
    match ast.expr_data(skip_parentheses(ast, expr)) {
        ExprData::StringLiteral(literal) => ast.get_wtf8(literal.value(ast)).as_str(),
        ExprData::TemplateLiteral(template) => template_literal_string(ast, template)?.0.as_str(),
        _ => None,
    }
}

/// Returns a shorter key representation when `key` is a string literal or
/// no-expression template literal spelling an ASCII identifier name or a
/// canonical safe integer.
fn shorten_string_key(ast: &Ast<'_>, key: PropertyKey) -> Option<ShortKey> {
    let name = string_key_name(ast, key)?;
    if is_ascii_identifier_name(name) {
        return Some(short_identifier(name));
    }
    parse_canonical_integer(name.as_bytes()).map(ShortKey::Integer)
}

/// Returns the unwrapped expression when a computed `key` is a constant string
/// literal (or no-expression template literal) accepted by `allow_string`, or a
/// non-negative finite numeric literal.
fn uncomputable_key(
    ast: &mut Ast<'_>,
    key: PropertyKey,
    allow_string: impl FnOnce(&[u8]) -> bool,
) -> Option<Expr> {
    let PropertyKeyData::Expr(expr) = ast.property_key_data(key) else {
        return None;
    };
    let inner = skip_parentheses(ast, expr);
    match ast.expr_data(inner) {
        ExprData::StringLiteral(literal) => {
            allow_string(ast.get_wtf8(literal.value(ast)).as_bytes()).then_some(inner)
        }
        ExprData::TemplateLiteral(template) => {
            let (cooked, template_len) = template_literal_string(ast, template)?;
            if !allow_string(cooked.as_bytes()) {
                return None;
            }
            // Removing `[` and `]` saves 2 bytes; only uncompute when the
            // resulting non-computed key is no longer than `[`...`]`.
            let short = cooked.as_str().is_some_and(|s| {
                is_ascii_identifier_name(s) || parse_canonical_integer(s.as_bytes()).is_some()
            });
            if !short && quoted_length(cooked) > template_len + 2 {
                return None;
            }
            let span = inner.span(ast);
            let value = cooked.clone_in(ast.allocator());
            let value = ast.add_wtf8(value);
            let raw = ast.empty_utf8();
            Some(Expr::StringLiteral(ast.string_literal(span, value, raw)))
        }
        ExprData::NumericLiteral(literal) => {
            let value = literal.value(ast);
            (value.is_finite() && !value.is_sign_negative()).then_some(inner)
        }
        _ => None,
    }
}

fn make_short_key(ast: &mut Ast<'_>, key: PropertyKey, short: ShortKey) -> PropertyKey {
    let span = ast.span(key.node_id());
    match short {
        ShortKey::ShortIdentifier { buf, len } => {
            let name = std::str::from_utf8(&buf[..usize::from(len)]).unwrap();
            let name = ast.add_utf8(name);
            PropertyKey::IdentifierName(ast.identifier_name(span, name))
        }
        ShortKey::LongIdentifier(name) => {
            let name = ast.add_utf8(&name);
            PropertyKey::IdentifierName(ast.identifier_name(span, name))
        }
        ShortKey::Integer(number) => {
            let literal = ast.numeric_literal(span, number as f64, None);
            PropertyKey::Expr(Expr::NumericLiteral(literal))
        }
    }
}

fn shorten_plain_key(ast: &mut Ast<'_>, key: PropertyKey) -> Option<PropertyKey> {
    let short = shorten_string_key(ast, key)?;
    Some(make_short_key(ast, key, short))
}

/// Rewrites `a["b"]` to `a.b` and `a["404"]` to `a[404]`.
pub(super) fn member(ast: &mut Ast<'_>, node: MemberExpression) {
    if !node.computed(ast) {
        return;
    }
    let key = node.property(ast);
    let Some(name) = string_key_name(ast, key) else {
        return;
    };
    let (short, is_identifier) = if is_ascii_identifier_name(name) {
        // `1.b` does not parse.
        if matches!(
            ast.expr_data(skip_parentheses(ast, node.object(ast))),
            ExprData::NumericLiteral(_)
        ) {
            return;
        }
        (short_identifier(name), true)
    } else if let Some(number) = parse_canonical_integer(name.as_bytes()) {
        (ShortKey::Integer(number), false)
    } else {
        return;
    };
    let property = make_short_key(ast, key, short);
    node.set_property(ast, property);
    if is_identifier {
        node.set_computed(ast, false);
    }
}

/// Shortens computed and string keys of an object property, keeping
/// `{ ["__proto__"]: v }` computed because `{ __proto__: v }` sets the
/// prototype.
#[inline]
pub(super) fn object_property(ast: &mut Ast<'_>, node: ObjectProperty) {
    let key = node.key(ast);
    if !node.computed(ast)
        && matches!(
            ast.property_key_data(key),
            PropertyKeyData::IdentifierName(_)
        )
    {
        return;
    }
    object_property_slow(ast, node, key);
}

#[inline(never)]
fn object_property_slow(ast: &mut Ast<'_>, node: ObjectProperty, mut key: PropertyKey) {
    if node.computed(ast) {
        let is_data = node.kind(ast) == PropertyKind::Init && !node.method(ast);
        let Some(inner) = uncomputable_key(ast, key, |bytes| !is_data || bytes != b"__proto__")
        else {
            return;
        };
        let unwrapped = PropertyKey::Expr(inner);
        if unwrapped.node_id() != key.node_id() {
            node.set_key(ast, unwrapped);
            key = unwrapped;
        }
        node.set_computed(ast, false);
    }
    if let Some(short) = shorten_plain_key(ast, key) {
        node.set_key(ast, short);
    }
}

/// Shortens computed and string keys of a class method, keeping non-static
/// `["constructor"]`, `["#constructor"]`, and `static ["prototype"]` computed.
#[inline]
pub(super) fn method_definition(ast: &mut Ast<'_>, node: MethodDefinition) {
    let key = node.key(ast);
    if !node.computed(ast)
        && matches!(
            ast.property_key_data(key),
            PropertyKeyData::IdentifierName(_)
        )
    {
        return;
    }
    method_definition_slow(ast, node, key);
}

#[inline(never)]
fn method_definition_slow(ast: &mut Ast<'_>, node: MethodDefinition, mut key: PropertyKey) {
    if node.computed(ast) {
        let is_static = node.r#static(ast);
        let Some(inner) = uncomputable_key(ast, key, |bytes| {
            bytes != b"#constructor"
                && if is_static {
                    bytes != b"prototype"
                } else {
                    bytes != b"constructor"
                }
        }) else {
            return;
        };
        let unwrapped = PropertyKey::Expr(inner);
        if unwrapped.node_id() != key.node_id() {
            node.set_key(ast, unwrapped);
            key = unwrapped;
        }
        node.set_computed(ast, false);
    }
    if let Some(short) = shorten_plain_key(ast, key) {
        node.set_key(ast, short);
    }
}

/// Shortens computed and string keys of a class field, keeping
/// `["constructor"]`, `["#constructor"]`, and `static ["prototype"]` computed.
#[inline]
pub(super) fn property_definition(ast: &mut Ast<'_>, node: PropertyDefinition) {
    let key = node.key(ast);
    if !node.computed(ast)
        && matches!(
            ast.property_key_data(key),
            PropertyKeyData::IdentifierName(_)
        )
    {
        return;
    }
    property_definition_slow(ast, node, key);
}

#[inline(never)]
fn property_definition_slow(ast: &mut Ast<'_>, node: PropertyDefinition, mut key: PropertyKey) {
    if node.computed(ast) {
        let is_static = node.r#static(ast);
        let Some(inner) = uncomputable_key(ast, key, |bytes| {
            bytes != b"constructor"
                && bytes != b"#constructor"
                && (!is_static || bytes != b"prototype")
        }) else {
            return;
        };
        let unwrapped = PropertyKey::Expr(inner);
        if unwrapped.node_id() != key.node_id() {
            node.set_key(ast, unwrapped);
            key = unwrapped;
        }
        node.set_computed(ast, false);
    }
    if let Some(short) = shorten_plain_key(ast, key) {
        node.set_key(ast, short);
    }
}

/// Shortens computed and string keys of an object destructuring property.
#[inline]
pub(super) fn binding_property(ast: &mut Ast<'_>, node: BindingProperty) {
    let key = node.key(ast);
    if !node.computed(ast)
        && matches!(
            ast.property_key_data(key),
            PropertyKeyData::IdentifierName(_)
        )
    {
        return;
    }
    binding_property_slow(ast, node, key);
}

#[inline(never)]
fn binding_property_slow(ast: &mut Ast<'_>, node: BindingProperty, mut key: PropertyKey) {
    if node.computed(ast) {
        let Some(inner) = uncomputable_key(ast, key, |_| true) else {
            return;
        };
        let unwrapped = PropertyKey::Expr(inner);
        if unwrapped.node_id() != key.node_id() {
            node.set_key(ast, unwrapped);
            key = unwrapped;
        }
        node.set_computed(ast, false);
    }
    if let Some(short) = shorten_plain_key(ast, key) {
        node.set_key(ast, short);
    }
}
