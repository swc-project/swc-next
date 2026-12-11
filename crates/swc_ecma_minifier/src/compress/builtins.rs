//! Simplifies calls and `new` expressions on standard global constructors
//! (`pristine_globals`).
//!
//! Drops redundant `new` on `Object`, `Array`, `Function`, `Error` subclasses,
//! and `RegExp` (with string arguments); replaces empty or safe `Array(...)`
//! calls with array literals; omits zero-length arguments on standard typed
//! array constructors; and unwraps `Object(expr)(...)` indirect calls.
//!
//! ```js
//! // Before
//! throw new Error("fail");
//! const list = new Array(0);
//! const buf = new Uint32Array(0);
//! Object(mod.run)(x);
//!
//! // After
//! throw Error("fail");
//! const list = [];
//! const buf = new Uint32Array;
//! (0, mod.run)(x);
//! ```

use swc_next_ecma_ast::{
    Argument, ArgumentData, Ast, CallExpression, Expr, ExprData, GetSpan, NewExpression, Span,
    SubRange,
};

use super::{
    Compressor, dead_code,
    types::{PrimitiveType, primitive_type},
    unbound_value,
    value::{Value, skip_parentheses},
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
/// with or without `new` (with `RegExp`'s argument check). Indices from
/// `TYPED_ARRAY_START` onward are typed array constructors, which always
/// require `new`.
const TYPED_ARRAY_START: usize = 12;

/// Returns the index of `name` if it is a tracked global constructor.
///
/// Indices `0..12` are constructors where `new` can be dropped (`Object`,
/// `Array`, `Function`, `Error` subclasses, and `RegExp`); indices `12..24` are
/// standard typed array constructors.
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
        b'O' if name == b"Object" => OBJECT,
        b'R' => match name {
            b"RangeError" => 6,
            b"ReferenceError" => 7,
            b"RegExp" => REGEXP,
            _ => return None,
        },
        b'S' if name == b"SyntaxError" => 8,
        b'T' if name == b"TypeError" => 9,
        b'U' => match name {
            b"URIError" => 10,
            b"Uint8Array" => 13,
            b"Uint8ClampedArray" => 14,
            b"Uint16Array" => 16,
            b"Uint32Array" => 18,
            _ => return None,
        },
        _ => return None,
    })
}

#[inline]
fn is_typed_array(index: usize) -> bool {
    index >= TYPED_ARRAY_START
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
        if index == ARRAY
            && new.type_arguments(ast).is_none()
            && let Some(array) = array_literal(ast, node.span(ast), new.arguments(ast))
        {
            return Some(array);
        }
        if is_typed_array(index) {
            if is_zero_typed_array_length(ast, new.arguments(ast)) {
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

    /// Simplifies a call expression involving unshadowed global constructors:
    /// - replaces `Array()` / `Array(0)` / safe `Array(...)` with an array literal,
    /// - unwraps `Object(expr)(...)` into `(0, expr)(...)` (or `expr(...)`).
    pub(super) fn compress_builtin_call(
        &self,
        ast: &mut Ast<'_>,
        node: Expr,
        call: CallExpression,
    ) -> Option<Expr> {
        if call.optional(ast) {
            return None;
        }
        let callee = call.callee(ast);
        let inner = skip_parentheses(ast, callee);
        match ast.expr_data(inner) {
            ExprData::IdentifierReference(ident) => {
                if self.candidates.constructors.contains(inner.node_id())
                    && ident.name(ast).len() == 5
                    && ast.get_utf8(ident.name(ast)) == "Array"
                    && call.type_arguments(ast).is_none()
                {
                    return array_literal(ast, node.span(ast), call.arguments(ast));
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
            "function f(){return Object(void 0)?.()}"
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
}
