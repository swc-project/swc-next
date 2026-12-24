use swc_next_allocator::wtf8::{CodePoint, Wtf8Buf};
use swc_next_ecma_ast::*;

use crate::css::minify_quasis;

// Minify raw text (as the upstream plugin does), then cook the new quasis so
// downstream transforms and printers see the same value as a JS engine.
fn cook(raw: &str) -> Option<Wtf8Buf> {
    let mut chars = raw.chars();
    let mut out = Wtf8Buf::new();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push_char(c);
            continue;
        }
        let escaped = match chars.next()? {
            '\n' | '\u{2028}' | '\u{2029}' => continue,
            '0' if !chars.as_str().starts_with(|c: char| c.is_ascii_digit()) => '\0',
            '0'..='9' => return None,
            'b' => '\u{8}',
            't' => '\t',
            'n' => '\n',
            'v' => '\u{b}',
            'f' => '\u{c}',
            'r' => '\r',
            kind @ ('x' | 'u') => {
                let digits = if kind == 'u' && chars.as_str().starts_with('{') {
                    chars.next();
                    let (digits, rest) = chars.as_str().split_once('}')?;
                    chars = rest.chars();
                    digits
                } else {
                    let count = if kind == 'x' { 2 } else { 4 };
                    let digits = chars.as_str().get(..count)?;
                    chars = chars.as_str()[count..].chars();
                    digits
                };
                if digits.is_empty() || !digits.bytes().all(|c| c.is_ascii_hexdigit()) {
                    return None;
                }
                out.push(CodePoint::from_u32(u32::from_str_radix(digits, 16).ok()?)?);
                continue;
            }
            c => c,
        };
        out.push_char(escaped);
    }
    Some(out)
}

pub fn minify(ast: &mut Ast, tpl: TemplateLiteral) {
    let quasis = tpl.quasis(ast);
    let raw = quasis
        .iter()
        .map(|s| ast.get_utf8(ast.get_node_in_sub_range(s).raw(ast)))
        .collect::<Vec<_>>();
    let (values, retained) = minify_quasis(&raw);
    let mut next = Vec::with_capacity(values.len());
    for (i, value) in values.iter().enumerate() {
        let tail = i + 1 == values.len();
        let raw = ast.add_utf8(value);
        let (cooked, invalid) = if value.contains('\\') {
            cook(value).map_or((ast.empty_wtf8(), true), |v| (ast.add_wtf8(&v), false))
        } else {
            (raw.into(), false)
        };
        next.push(ast.template_element(DUMMY_SP, cooked, raw, tail, invalid));
    }
    let next = ast.add_sub_range(next);
    tpl.set_quasis(ast, next);
    let exprs = tpl.expressions(ast);
    if retained.len() != exprs.len() {
        let kept: Vec<_> = retained
            .into_iter()
            .map(|i| exprs.get_node(ast, i).unwrap())
            .collect();
        let kept = ast.add_sub_range(kept);
        tpl.set_expressions(ast, kept);
    }
}

pub fn lower(ast: &mut Ast, tagged: TaggedTemplateExpression, pure: bool) -> Expr {
    let tpl = tagged.quasi(ast);
    let mut elements = Vec::new();
    for slot in tpl.quasis(ast).iter() {
        let quasi = ast.get_node_in_sub_range(slot);
        let span = quasi.span(ast);
        let value = if quasi.is_cooked_undefined(ast) {
            let zero = ast.expr_numeric_literal(DUMMY_SP, 0., None);
            ast.expr_unary_expression(span, zero, UnaryOperator::Void)
        } else {
            quasi.set_tail(ast, true);
            let quasis = ast.add_sub_range([quasi]);
            ast.expr_template_literal(span, quasis, SubRange::empty())
        };
        elements.push(Some(Argument::Expr(value)));
    }
    let elements = ast.add_sub_range(elements);
    let array = ast.expr_array_expression(DUMMY_SP, elements);
    let mut args = vec![Argument::Expr(array)];
    args.extend(
        tpl.expressions(ast)
            .iter()
            .map(|s| Argument::Expr(ast.get_node_in_sub_range(s))),
    );
    let args = ast.add_sub_range(args);
    let call = ast.call_expression(
        tagged.span(ast),
        tagged.tag(ast),
        tagged.type_arguments(ast),
        args,
        false,
    );
    if pure {
        call.set_pure(ast, true);
    }
    Expr::CallExpression(call)
}
