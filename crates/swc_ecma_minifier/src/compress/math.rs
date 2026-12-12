//! Folds exact constant `Math` calls and rewrites `Math.pow(a, b)` to `a ** b`.
//!
//! Applies when `Math` is an unshadowed, unpatched global (`pristine_globals`).
//! Only ECMAScript / IEEE-754 exact methods are folded; transcendental methods
//! are left intact.
//!
//! ```js
//! // Before
//! function f(x) {
//!     return Math.pow(x, 2) + Math.floor(3.8) + Math.max(1, 2, 3);
//! }
//!
//! // After
//! function f(x) {
//!     return x ** 2 + 6;
//! }
//! ```

use swc_next_ecma_ast::{
    ArgumentData, Ast, BinaryOperator, CallExpression, Expr, ExprData, GetSpan, MemberExpression,
};

use super::{
    Compressor, calls, substitution_length, types,
    value::{Value, exponentiate, skip_parentheses, to_int32, to_uint32},
};

/// Whether `expr` is guaranteed to evaluate to a non-BigInt primitive (or throw)
/// without converting via user code.
fn is_non_bigint_primitive(ast: &Ast<'_>, expr: Expr) -> bool {
    types::primitive_type(ast, expr).is_some()
        || matches!(Value::of(ast, expr), Some(Value::Null | Value::Undefined))
}

/// ECMAScript `Math.round(x)`: rounds half toward `+Infinity` and preserves `-0`.
fn math_round(x: f64) -> f64 {
    if !x.is_finite() || x.fract() == 0.0 {
        return x;
    }
    if x > 0.0 {
        if x < 0.5 {
            return 0.0;
        }
    } else if x >= -0.5 {
        return -0.0;
    }
    let floor = x.floor();
    if x - floor >= 0.5 { floor + 1.0 } else { floor }
}

/// ECMAScript `Math.sign(x)`: preserves `NaN`, `+0`, and `-0`.
fn math_sign(x: f64) -> f64 {
    if x.is_nan() || x == 0.0 {
        x
    } else if x < 0.0 {
        -1.0
    } else {
        1.0
    }
}

/// ECMAScript `Math.min(...args)`: preserves `NaN` and orders `-0 < +0`.
fn math_min(args: &[f64]) -> f64 {
    let mut best = f64::INFINITY;
    for &x in args {
        if x.is_nan() {
            return f64::NAN;
        }
        if x < best || (x == 0.0 && best == 0.0 && x.is_sign_negative()) {
            best = x;
        }
    }
    best
}

/// ECMAScript `Math.max(...args)`: preserves `NaN` and orders `+0 > -0`.
fn math_max(args: &[f64]) -> f64 {
    let mut best = f64::NEG_INFINITY;
    for &x in args {
        if x.is_nan() {
            return f64::NAN;
        }
        if x > best || (x == 0.0 && best == 0.0 && x.is_sign_positive()) {
            best = x;
        }
    }
    best
}

impl Compressor {
    /// Folds exact constant `Math.*` calls and rewrites `Math.pow(a, b)` to
    /// `a ** b` when `target >= 2016`.
    pub(super) fn compress_math_call(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
    ) -> Option<Expr> {
        if !self.options.pristine_globals || !self.candidates.has_math_reads || call.optional(ast) {
            return None;
        }
        let ExprData::MemberExpression(member) =
            ast.expr_data(skip_parentheses(ast, call.callee(ast)))
        else {
            return None;
        };
        if member.optional(ast) {
            return None;
        }
        let receiver = skip_parentheses(ast, member.object(ast));
        let ExprData::IdentifierReference(ident) = ast.expr_data(receiver) else {
            return None;
        };
        if ident.name(ast).len() != 4 || !self.candidates.math_reads.contains(receiver.node_id()) {
            return None;
        }
        self.compress_math_member_call(ast, node, call, member)
    }

    pub(super) fn compress_math_member_call(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
        member: MemberExpression,
    ) -> Option<Expr> {
        let method = calls::property_name(ast, member)?;
        let arguments = call.arguments(ast);

        // Shorten `Math.pow(a, b)` to `a ** b` (and fold if shorter than `a ** b`).
        if method == "pow" && self.options.target >= 2016 && arguments.len() == 2 {
            let mut iter = arguments.iter();
            let first = ast.get_node_in_sub_range(iter.next()?);
            let second = ast.get_node_in_sub_range(iter.next()?);
            if let (ArgumentData::Expr(lhs), ArgumentData::Expr(rhs)) =
                (ast.argument_data(first), ast.argument_data(second))
                && (is_non_bigint_primitive(ast, rhs) || is_non_bigint_primitive(ast, lhs))
            {
                let span = node.span(ast);
                let binary = ast.binary_expression(span, lhs, rhs, BinaryOperator::Exponent);
                let expr = Expr::BinaryExpression(binary);
                if self.options.evaluate
                    && let Some(folded) = self.fold_binary(ast, expr, binary)
                {
                    return Some(folded);
                }
                return Some(expr);
            }
        }

        if !self.options.evaluate {
            return None;
        }
        if !matches!(
            method,
            "abs"
                | "ceil"
                | "floor"
                | "trunc"
                | "round"
                | "sign"
                | "min"
                | "max"
                | "fround"
                | "imul"
                | "clz32"
                | "pow"
                | "sqrt"
        ) {
            return None;
        }

        let mut nums = Vec::with_capacity(arguments.len());
        let mut orig_cost = "Math.".len() + method.len() + "()".len();
        for (i, id) in arguments.iter().enumerate() {
            let ArgumentData::Expr(arg) = ast.argument_data(ast.get_node_in_sub_range(id)) else {
                return None;
            };
            let value = Value::of(ast, arg)?;
            if value == Value::BigInt {
                return None;
            }
            if i > 0 {
                orig_cost += 1;
            }
            orig_cost += substitution_length(value, self.options.booleans);
            nums.push(value.to_number()?);
        }

        let arg0 = nums.first().copied().unwrap_or(f64::NAN);
        let result = match method {
            "abs" => arg0.abs(),
            "ceil" => arg0.ceil(),
            "floor" => arg0.floor(),
            "trunc" => arg0.trunc(),
            "round" => math_round(arg0),
            "sign" => math_sign(arg0),
            "min" => math_min(&nums),
            "max" => math_max(&nums),
            "fround" => (arg0 as f32) as f64,
            "imul" => {
                let a = to_int32(arg0);
                let b = to_int32(nums.get(1).copied().unwrap_or(f64::NAN));
                f64::from(a.wrapping_mul(b))
            }
            "clz32" => f64::from(to_uint32(arg0).leading_zeros()),
            "pow" => exponentiate(arg0, nums.get(1).copied().unwrap_or(f64::NAN)),
            "sqrt" => arg0.sqrt(),
            _ => return None,
        };

        let result_value = Value::Number(result);
        if self.cost(result_value) > orig_cost {
            return None;
        }
        let span = node.span(ast);
        self.value_expr(ast, span, result_value)
    }
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;
    use swc_next_ecma_codegen::{Options as GeneratorOptions, generate};
    use swc_next_ecma_parser::{NoTokenParserConfig, Options as ParseOptions, Parser};

    use crate::{CompressOptions, Minifier, MinifierOptions};

    fn minify_once(source: &str, compress: CompressOptions) -> String {
        let allocator = Allocator::new();
        let result = Parser::init(
            &allocator,
            source,
            ParseOptions {
                preserve_parens: false,
                ..ParseOptions::default()
            },
            NoTokenParserConfig,
        )
        .parse();
        assert!(result.diagnostics.is_empty());
        let mut ast = result.ast;
        let options = MinifierOptions {
            compress: Some(compress),
            mangle: None,
        };
        Minifier::minify(&mut ast, options);
        generate(
            &ast,
            GeneratorOptions {
                minify: true,
                ..GeneratorOptions::default()
            },
        )
        .code
    }

    fn minify_with(source: &str, compress: CompressOptions) -> String {
        let output = minify_once(source, compress.clone());
        assert_eq!(minify_once(&output, compress), output);
        output
    }

    fn minify(source: &str) -> String {
        minify_with(source, CompressOptions::default())
    }

    #[test]
    fn math_pow() {
        let es5 = CompressOptions {
            target: 5,
            ..CompressOptions::default()
        };
        let unpristine = CompressOptions {
            pristine_globals: false,
            ..CompressOptions::default()
        };

        assert_eq!(
            minify("function f(x){return Math.pow(x,2)}"),
            "function f(x){return x**2}"
        );

        assert_eq!(
            minify("function f(x){return Math.pow(2,x)}"),
            "function f(x){return 2**x}"
        );

        assert_eq!(
            minify("function f(x){return Math.pow(-x,2)}"),
            "function f(x){return(-x)**2}"
        );

        assert_eq!(
            minify("async function f(x){return Math.pow(await x,2)}"),
            "async function f(x){return(await x)**2}"
        );

        assert_eq!(
            minify("function f(x){return Math['pow'](x,2)}"),
            "function f(x){return x**2}"
        );

        assert_eq!(
            minify("function f(){return Math.pow(2,3)}"),
            "function f(){return 8}"
        );

        assert_eq!(
            minify("function f(){return Math.pow(2,20)}"),
            "function f(){return 2**20}"
        );

        assert_eq!(
            minify("function f(){return Math.pow(2,.5)}"),
            "function f(){return 2**.5}"
        );

        assert_eq!(
            minify("function f(a){return Math.pow(a,2n)}"),
            "function f(a){return Math.pow(a,2n)}"
        );

        assert_eq!(
            minify("function f(){return Math.pow(2n,3n)}"),
            "function f(){return Math.pow(2n,3n)}"
        );

        assert_eq!(
            minify("function f(a,b){return Math.pow(a,b)}"),
            "function f(a,b){return Math.pow(a,b)}"
        );

        assert_eq!(
            minify("function f(x){return Math?.pow(x,2)}"),
            "function f(x){return Math?.pow(x,2)}"
        );

        assert_eq!(
            minify("function f(x){return Math.pow?.(x,2)}"),
            "function f(x){return Math.pow?.(x,2)}"
        );

        assert_eq!(
            minify("function f(x){return Math.pow(...x)}"),
            "function f(x){return Math.pow(...x)}"
        );

        assert_eq!(
            minify_with("function f(x){return Math.pow(x,2)}", es5.clone()),
            "function f(x){return Math.pow(x,2)}"
        );

        assert_eq!(
            minify_with("function f(){return Math.pow(2,3)}", es5),
            "function f(){return 8}"
        );

        assert_eq!(
            minify_with("function f(x){return Math.pow(x,2)}", unpristine),
            "function f(x){return Math.pow(x,2)}"
        );
    }

    #[test]
    fn math_constant_calls() {
        let unpristine = CompressOptions {
            pristine_globals: false,
            ..CompressOptions::default()
        };

        assert_eq!(
            minify("function f(){return Math.floor(3.8)+Math.max(1,2,3)}"),
            "function f(){return 6}"
        );

        assert_eq!(
            minify("function f(){return Math.abs(-5)}"),
            "function f(){return 5}"
        );

        assert_eq!(
            minify("function f(){return Math.abs(-0)}"),
            "function f(){return 0}"
        );

        assert_eq!(
            minify("function f(){return Math.ceil(-0.5)}"),
            "function f(){return-0}"
        );

        assert_eq!(
            minify("function f(){return Math.trunc(-0.5)}"),
            "function f(){return-0}"
        );

        assert_eq!(
            minify("function f(){return Math.round(-0.5)}"),
            "function f(){return-0}"
        );

        assert_eq!(
            minify("function f(){return Math.round(0.49999999999999994)}"),
            "function f(){return 0}"
        );

        assert_eq!(
            minify("function f(){return Math.round(-1.5)}"),
            "function f(){return-1}"
        );

        assert_eq!(
            minify("function f(){return Math.round(-3.5)}"),
            "function f(){return-3}"
        );

        assert_eq!(
            minify("function f(){return Math.round(-1.5000000000000002)}"),
            "function f(){return-2}"
        );

        assert_eq!(
            minify("function f(){return Math.sign(-0)}"),
            "function f(){return-0}"
        );

        assert_eq!(
            minify("function f(){return Math.sign(-5)}"),
            "function f(){return-1}"
        );

        assert_eq!(
            minify("function f(){return Math.min(-0,0)}"),
            "function f(){return-0}"
        );

        assert_eq!(
            minify("function f(){return Math.max(-0,0)}"),
            "function f(){return 0}"
        );

        assert_eq!(
            minify("function f(){return Math.min()}"),
            "function f(){return 1/0}"
        );

        assert_eq!(
            minify("function f(){return Math.max()}"),
            "function f(){return-1/0}"
        );

        assert_eq!(
            minify("function f(){return Math.min(1,NaN)}"),
            "function f(){return 0/0}"
        );

        assert_eq!(
            minify("function f(){return Math.fround(0.5)}"),
            "function f(){return .5}"
        );

        assert_eq!(
            minify("function f(){return Math.fround(0.1)}"),
            "function f(){return Math.fround(.1)}"
        );

        assert_eq!(
            minify("function f(){return Math.imul(-1,5)}"),
            "function f(){return-5}"
        );

        assert_eq!(
            minify("function f(){return Math.clz32(1)}"),
            "function f(){return 31}"
        );

        assert_eq!(
            minify("function f(){return Math.clz32(0)}"),
            "function f(){return 32}"
        );

        assert_eq!(
            minify("function f(){return Math.sqrt(9)}"),
            "function f(){return 3}"
        );

        assert_eq!(
            minify("function f(){return Math.sqrt(2)}"),
            "function f(){return Math.sqrt(2)}"
        );

        assert_eq!(
            minify("function f(){return Math.sin(0)}"),
            "function f(){return Math.sin(0)}"
        );

        assert_eq!(
            minify("function f(){return Math.floor(1n)}"),
            "function f(){return Math.floor(1n)}"
        );

        assert_eq!(
            minify_with("function f(){return Math.floor(3.8)}", unpristine),
            "function f(){return Math.floor(3.8)}"
        );
    }

    #[test]
    fn math_shadowing_and_patching() {
        assert_eq!(
            minify("function f(Math){return Math.floor(3.8)}"),
            "function f(Math){return Math.floor(3.8)}"
        );

        assert_eq!(
            minify("Math.floor=g;function f(){return Math.floor(3.8)}"),
            "function f(){return Math.floor(3.8)}Math.floor=g;"
        );

        assert_eq!(
            minify("Math=g;function f(){return Math.floor(3.8)}"),
            "function f(){return Math.floor(3.8)}Math=g;"
        );

        assert_eq!(
            minify("globalThis.Math=g;function f(){return Math.floor(3.8)}"),
            "function f(){return Math.floor(3.8)}globalThis.Math=g;"
        );

        assert_eq!(
            minify("globalThis.Math.pow=g;function f(x){return Math.pow(x,2)}"),
            "function f(x){return Math.pow(x,2)}globalThis.Math.pow=g;"
        );

        assert_eq!(
            minify("function f(o){with(o)return Math.floor(3.8)}"),
            "function f(o){with(o)return Math.floor(3.8)}"
        );
    }

    #[test]
    fn math_namespace_alias() {
        assert_eq!(
            minify("const m=globalThis.Math;m.floor=g;function f(){return Math.floor(3.8)}"),
            "function f(){return Math.floor(3.8)}let m=globalThis.Math;m.floor=g;"
        );

        assert_eq!(
            minify("const m=window[\"Math\"];m.floor=g;function f(){return Math.floor(3.8)}"),
            "function f(){return Math.floor(3.8)}let m=window.Math;m.floor=g;"
        );

        assert_eq!(
            minify("function f(){return globalThis.Math.floor(3.8)}"),
            "function f(){return globalThis.Math.floor(3.8)}"
        );

        assert_eq!(
            minify("function f(){return Math.floor(3.8)}"),
            "function f(){return 3}"
        );
    }
}
