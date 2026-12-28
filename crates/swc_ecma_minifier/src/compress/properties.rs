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

use super::{
    quoted_length, template_quasi_length,
    value::{skip_parentheses, static_template_cooked, string_literal},
};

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

enum ShortKey<'a> {
    Identifier(&'a str),
    Integer(u64),
}

/// Extracts the cooked string and printed template length (including backticks)
/// of a no-expression template literal.
fn template_literal_string<'a>(
    ast: &Ast<'a>,
    template: TemplateLiteral,
) -> Option<(&'a Wtf8, usize)> {
    let cooked = static_template_cooked(ast, template)?;
    Some((cooked, 2 + template_quasi_length(cooked)))
}

fn string_key_name<'a>(ast: &Ast<'a>, key: PropertyKey) -> Option<&'a str> {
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
fn shorten_string_key<'a>(ast: &Ast<'a>, key: PropertyKey) -> Option<ShortKey<'a>> {
    let name = string_key_name(ast, key)?;
    if is_ascii_identifier_name(name) {
        return Some(ShortKey::Identifier(name));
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
            Some(string_literal(ast, span, value))
        }
        ExprData::NumericLiteral(literal) => {
            let value = literal.value(ast);
            (value.is_finite() && !value.is_sign_negative()).then_some(inner)
        }
        _ => None,
    }
}

fn make_short_key<'a>(ast: &mut Ast<'a>, key: PropertyKey, short: ShortKey<'a>) -> PropertyKey {
    let span = ast.span(key.node_id());
    match short {
        ShortKey::Identifier(name) => {
            let name = ast.add_utf8(name);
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
        (ShortKey::Identifier(name), true)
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

/// Computes the uncomputed/shortened `(new_key, became_uncomputed)` update for
/// a property, method, class field, or binding property key.
fn shorten_property_key(
    ast: &mut Ast<'_>,
    mut key: PropertyKey,
    computed: bool,
    allow_string: impl Fn(&[u8]) -> bool,
) -> (Option<PropertyKey>, bool) {
    let mut updated_key = None;
    let mut uncomputed = false;
    if computed {
        let Some(inner) = uncomputable_key(ast, key, allow_string) else {
            return (None, false);
        };
        let unwrapped = PropertyKey::Expr(inner);
        if unwrapped.node_id() != key.node_id() {
            updated_key = Some(unwrapped);
            key = unwrapped;
        }
        uncomputed = true;
    }
    if let Some(short) = shorten_plain_key(ast, key) {
        updated_key = Some(short);
    }
    (updated_key, uncomputed)
}

#[inline(never)]
fn object_property_slow(ast: &mut Ast<'_>, node: ObjectProperty, key: PropertyKey) {
    let is_data = node.kind(ast) == PropertyKind::Init && !node.method(ast);
    let (new_key, uncomputed) = shorten_property_key(ast, key, node.computed(ast), |bytes| {
        !is_data || bytes != b"__proto__"
    });
    if let Some(new_key) = new_key {
        node.set_key(ast, new_key);
    }
    if uncomputed {
        node.set_computed(ast, false);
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
fn method_definition_slow(ast: &mut Ast<'_>, node: MethodDefinition, key: PropertyKey) {
    let is_static = node.r#static(ast);
    let (new_key, uncomputed) = shorten_property_key(ast, key, node.computed(ast), |bytes| {
        bytes != b"#constructor"
            && if is_static {
                bytes != b"prototype"
            } else {
                bytes != b"constructor"
            }
    });
    if let Some(new_key) = new_key {
        node.set_key(ast, new_key);
    }
    if uncomputed {
        node.set_computed(ast, false);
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
fn property_definition_slow(ast: &mut Ast<'_>, node: PropertyDefinition, key: PropertyKey) {
    let is_static = node.r#static(ast);
    let (new_key, uncomputed) = shorten_property_key(ast, key, node.computed(ast), |bytes| {
        bytes != b"constructor" && bytes != b"#constructor" && (!is_static || bytes != b"prototype")
    });
    if let Some(new_key) = new_key {
        node.set_key(ast, new_key);
    }
    if uncomputed {
        node.set_computed(ast, false);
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
fn binding_property_slow(ast: &mut Ast<'_>, node: BindingProperty, key: PropertyKey) {
    let (new_key, uncomputed) = shorten_property_key(ast, key, node.computed(ast), |_| true);
    if let Some(new_key) = new_key {
        node.set_key(ast, new_key);
    }
    if uncomputed {
        node.set_computed(ast, false);
    }
}

#[cfg(test)]
mod tests {
    use super::super::tests::{minify_stable, no_mangle};
    use crate::{CompressOptions, MinifierOptions};

    #[test]
    fn canonical_integer_property_keys() {
        let no_mangle = no_mangle();
        let no_properties = MinifierOptions {
            define: None,
            compress: Some(CompressOptions {
                properties: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };

        let input = "function getStatus(handlers){return [{ \"404\": handlers[\"404\"] }, handlers[\"01\"]]}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function getStatus(handlers){return[{404:handlers[404]},handlers[\"01\"]]}"
        );

        let input = "x = { \"0\": a[\"0\"], \"9007199254740991\": a[\"9007199254740991\"] };";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "x={0:a[0],9007199254740991:a[9007199254740991]};");

        let output = minify_stable("x = { \"01\": a[\"-0\"], \"+1\": a[\"1.0\"] };", &no_mangle);
        assert_eq!(output, "x={\"01\":a[\"-0\"],\"+1\":a[\"1.0\"]};");

        let output = minify_stable("x = { \"1e3\": a[\"9007199254740992\"] };", &no_mangle);
        assert_eq!(output, "x={\"1e3\":a[\"9007199254740992\"]};");

        let output = minify_stable("x = 1[\"0\"];", &no_mangle);
        assert_eq!(output, "x=1[0];");

        let output = minify_stable("class C { \"404\"() {} static \"0\" = 1; }", &no_mangle);
        assert_eq!(output, "class C{404(){}static 0=1}");

        let output = minify_stable("const { \"404\": v } = o;", &no_mangle);
        assert_eq!(output, "const{404:v}=o;");

        let output = minify_stable("x = { \"404\": a[\"404\"] };", &no_properties);
        assert_eq!(output, "x={\"404\":a[\"404\"]};");
    }

    #[test]
    fn computed_property_keys() {
        let no_mangle = no_mangle();
        let no_properties = MinifierOptions {
            define: None,
            compress: Some(CompressOptions {
                properties: false,
                ..CompressOptions::default()
            }),
            mangle: None,
        };

        let input = r#"function makeRecord(value){return{["name"]:value,["__proto__"]:value}}"#;
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "function makeRecord(value){return{name:value,[\"__proto__\"]:value}}"
        );

        let input = "x = { [\"na\" + \"me\"]: 1, [\"404\"]: 2, [\"a-b\"]: 3, [404]: 4 };";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "x={name:1,404:2,\"a-b\":3,404:4};");

        let input = "x = { [\"__pro\" + \"to__\"]: a, get [\"__proto__\"]() { return 1; } };";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "x={[\"__proto__\"]:a,get __proto__(){return 1}};");

        let input = "x = { [-1]: 1, [-0]: 2, [NaN]: 3, [Infinity]: 4 };";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "x={[-1]:1,[-0]:2,[0/0]:3,[1/0]:4};");

        let input = "class C { [\"constructor\"]() {} static [\"prototype\"]() {} [\"#constructor\"]() {} static [\"#constructor\"]() {} [\"name\"]() {} static [\"404\"]() {} }";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "class C{[\"constructor\"](){}static[\"prototype\"](){}[\"#constructor\"](){}static[\"#constructor\"](){}name(){}static 404(){}}"
        );

        let input = "class C { [\"constructor\"] = 1; static [\"constructor\"] = 2; [\"#constructor\"] = 3; static [\"#constructor\"] = 4; static [\"prototype\"] = 5; [\"name\"] = 6; static [\"404\"] = 7; }";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(
            output,
            "class C{[\"constructor\"]=1;static [\"constructor\"]=2;[\"#constructor\"]=3;static [\"#constructor\"]=4;static [\"prototype\"]=5;name=6;static 404=7}"
        );

        let input = "const { [\"name\"]: a, [\"404\"]: b, [\"__proto__\"]: c } = o;";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "const{name:a,404:b,__proto__:c}=o;");

        let output = minify_stable("x = { [\"name\"]: 1 };", &no_properties);
        assert_eq!(output, "x={[\"name\"]:1};");
    }

    #[test]
    fn object_shorthand() {
        let default = MinifierOptions::default();
        let no_mangle = no_mangle();
        let es5 = MinifierOptions {
            define: None,
            compress: Some(CompressOptions {
                target: 5,
                ..CompressOptions::default()
            }),
            mangle: None,
        };
        let mangle_only = MinifierOptions {
            compress: None,
            ..MinifierOptions::default()
        };

        let input = "function f(x){function id(x){return x}return {x:x,y:id(x)}}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return{x,y:x}}");

        let input = "function f(x){return { [\"x\"]: x, \"y\": y };}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return{x,y}}");

        let output = minify_stable("function f(x){let a = x; return { x: a };}", &no_mangle);
        assert_eq!(output, "function f(x){return{x}}");

        let input = "function f(x){let k = (0, \"x\"); return { [k]: x };}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return{x}}");

        let input = "function f(x){function make(k, v){return { [k]: v };}return make(\"x\", x);}";
        let output = minify_stable(input, &no_mangle);
        assert_eq!(output, "function f(x){return{x}}");

        let output = minify_stable("x = { __proto__: __proto__ };", &no_mangle);
        assert_eq!(output, "x={__proto__:__proto__};");

        let output = minify_stable("x = { __proto__ };", &no_mangle);
        assert_eq!(output, "x={__proto__};");

        let input = "function f(x){function id(x){return x}return {x:x,y:id(x)}}";
        let output = minify_stable(input, &es5);
        assert_eq!(output, "function f(x){return{x:x,y:x}}");

        let output = minify_stable("x = { a };", &es5);
        assert_eq!(output, "x={a};");

        let output = minify_stable("function f(x){return { x: x };}", &default);
        assert_eq!(output, "function f(n){return{x:n}}");

        let output = minify_stable("function f(value){return { n: value };}", &default);
        assert_eq!(output, "function f(n){return{n}}");

        let input = "function f(value){return { n: value, value };}";
        let output = minify_stable(input, &mangle_only);
        assert_eq!(output, "function f(n){return{n:n,value:n}}");
    }
}
