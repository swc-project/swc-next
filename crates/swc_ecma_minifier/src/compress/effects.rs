//! Side-effect analysis of expressions.

use swc_next_ecma_ast::{
    Argument, ArgumentData, Ast, BinaryOperator, Class, ClassElementData, Expr, ExprData, NodeId,
    ObjectPropertyKindData, PropertyKey, PropertyKeyData, SubRange, UnaryOperator,
};

use super::value::{Value, skip_parentheses};

/// Returns whether evaluating `expr` may be observable: it may throw or run
/// code that reads or writes state.
///
/// The analysis is syntactic and conservative. Identifier references and
/// `this` may throw (unresolved names and temporal dead zones), and
/// conversions of operands that are not constant may call user code, so
/// they count as side effects. Creating functions, objects, and arrays from
/// side-effect-free parts does not, and neither does creating a class
/// whose heritage, computed keys, and members have no side effects; see
/// `computed_keys` and `class_members`.
/// A call or `new` expression with a `/* #__PURE__ */` annotation has the
/// side effects of its arguments only; see `pure_arguments`.
///
/// The cost is linear in the size of `expr`.
pub(super) fn may_have_side_effects(ast: &Ast<'_>, expr: Expr) -> bool {
    may_have_side_effects_with(ast, expr, &|_| false)
}

/// Like `may_have_side_effects`, but expressions that `replaced` accepts have
/// no side effects: the traversal replaces them, as it does the reads of
/// global constants and inlined bindings, before it inspects the expression
/// again.
pub(super) fn may_have_side_effects_with<R: Fn(NodeId) -> bool + ?Sized>(
    ast: &Ast<'_>,
    expr: Expr,
    replaced: &R,
) -> bool {
    may_have_side_effects_impl::<false, true, _, _>(ast, expr, replaced, &|_| false)
}

/// Like `may_have_side_effects`, but ignores purity annotations.
pub(super) fn may_run_code(ast: &Ast<'_>, expr: Expr) -> bool {
    may_have_side_effects_impl::<false, false, _, _>(ast, expr, &|_| false, &|_| false)
}

/// Like `may_have_side_effects_with_calls`, but ignores purity annotations.
pub(super) fn may_run_code_with_calls<
    R: Fn(NodeId) -> bool + ?Sized,
    C: Fn(Expr) -> bool + ?Sized,
>(
    ast: &Ast<'_>,
    expr: Expr,
    replaced: &R,
    pure_call: &C,
) -> bool {
    may_have_side_effects_impl::<true, false, _, _>(ast, expr, replaced, pure_call)
}

/// Like `may_have_side_effects_with`, and a call or `new` expression that
/// `pure_call` accepts has the side effects of its arguments only, as an
/// annotated one does; see `Reduction::is_pure_call` and
/// `Compressor::creates_empty_collection`.
pub(super) fn may_have_side_effects_with_calls<
    R: Fn(NodeId) -> bool + ?Sized,
    C: Fn(Expr) -> bool + ?Sized,
>(
    ast: &Ast<'_>,
    expr: Expr,
    replaced: &R,
    pure_call: &C,
) -> bool {
    may_have_side_effects_impl::<true, true, _, _>(ast, expr, replaced, pure_call)
}

fn may_have_side_effects_impl<
    const CHECK_CALLS: bool,
    const ANNOTATIONS: bool,
    R: Fn(NodeId) -> bool + ?Sized,
    C: Fn(Expr) -> bool + ?Sized,
>(
    ast: &Ast<'_>,
    expr: Expr,
    replaced: &R,
    pure_call: &C,
) -> bool {
    let effects = |expr: Expr| {
        may_have_side_effects_impl::<CHECK_CALLS, ANNOTATIONS, R, C>(ast, expr, replaced, pure_call)
    };
    let arguments_effects = |arguments: SubRange<Argument>| {
        arguments.iter().any(
            |id| match ast.argument_data(ast.get_node_in_sub_range(id)) {
                ArgumentData::Expr(argument) => effects(argument),
                // Spread runs the iterator protocol.
                ArgumentData::SpreadElement(_) => true,
            },
        )
    };
    if replaced(expr.node_id()) {
        return false;
    }
    let data = ast.expr_data(expr);
    match data {
        ExprData::StringLiteral(_)
        | ExprData::NumericLiteral(_)
        | ExprData::BigIntLiteral(_)
        | ExprData::BooleanLiteral(_)
        | ExprData::NullLiteral(_)
        | ExprData::RegExpLiteral(_)
        | ExprData::Function(_)
        | ExprData::ArrowFunctionExpression(_) => false,
        ExprData::Class(class) => {
            class.super_class(ast).is_some_and(effects)
                || computed_keys(ast, class).any(effects)
                || class_members(ast, class, &effects)
        }
        ExprData::CallExpression(call) => {
            if ANNOTATIONS && let Some(arguments) = pure_arguments(ast, expr) {
                arguments.iter().any(|id| {
                    let ArgumentData::Expr(e) = ast.argument_data(ast.get_node_in_sub_range(id))
                    else {
                        unreachable!();
                    };
                    effects(e)
                })
            } else if CHECK_CALLS && pure_call(expr) {
                arguments_effects(call.arguments(ast))
            } else {
                true
            }
        }
        ExprData::NewExpression(new) => {
            if ANNOTATIONS && let Some(arguments) = pure_arguments(ast, expr) {
                arguments.iter().any(|id| {
                    let ArgumentData::Expr(e) = ast.argument_data(ast.get_node_in_sub_range(id))
                    else {
                        unreachable!();
                    };
                    effects(e)
                })
            } else if CHECK_CALLS && pure_call(expr) {
                arguments_effects(new.arguments(ast))
            } else {
                true
            }
        }
        // Tagged substitutions are arguments; unlike a plain template they do not run ToString.
        ExprData::TaggedTemplateExpression(tagged) if ANNOTATIONS && tagged.pure(ast) => tagged
            .quasi(ast)
            .expressions(ast)
            .iter()
            .any(|slot| effects(ast.get_node_in_sub_range(slot))),
        ExprData::ParenthesizedExpression(parenthesized) => effects(parenthesized.expression(ast)),
        ExprData::SequenceExpression(sequence) => sequence
            .expressions(ast)
            .iter()
            .any(|id| effects(ast.get_node_in_sub_range(id))),
        // `ToString` of a constant cannot call user code or throw.
        ExprData::TemplateLiteral(template) => template
            .expressions(ast)
            .iter()
            .any(|id| Value::of(ast, ast.get_node_in_sub_range(id)).is_none()),
        ExprData::UnaryExpression(unary) => match unary.operator(ast) {
            UnaryOperator::Void | UnaryOperator::LogicalNot | UnaryOperator::Typeof => {
                effects(unary.argument(ast))
            }
            // Numeric conversion can call `valueOf` or throw.
            UnaryOperator::Negate | UnaryOperator::Positive | UnaryOperator::BitwiseNot => {
                Value::of_data(ast, data).is_none()
            }
            UnaryOperator::Delete => true,
        },
        ExprData::BinaryExpression(binary) => match binary.operator(ast) {
            BinaryOperator::StrictEqual | BinaryOperator::StrictNotEqual => {
                effects(binary.left(ast)) || effects(binary.right(ast))
            }
            // Other operators convert their operands.
            _ => Value::of_data(ast, data).is_none(),
        },
        ExprData::LogicalExpression(logical) => {
            effects(logical.left(ast)) || effects(logical.right(ast))
        }
        ExprData::ConditionalExpression(conditional) => {
            effects(conditional.test(ast))
                || effects(conditional.consequent(ast))
                || effects(conditional.alternate(ast))
        }
        ExprData::ArrayExpression(array) => array.elements(ast).iter().any(|id| {
            ast.get_node_in_sub_range(id)
                .is_some_and(|element| match ast.argument_data(element) {
                    ArgumentData::Expr(element) => effects(element),
                    // Spread runs the iterator protocol.
                    ArgumentData::SpreadElement(_) => true,
                })
        }),
        ExprData::ObjectExpression(object) => object.properties(ast).iter().any(|id| {
            match ast.object_property_kind_data(ast.get_node_in_sub_range(id)) {
                ObjectPropertyKindData::ObjectProperty(property) => {
                    // `ToPropertyKey` runs no user code; see `computed_keys`.
                    let key_has_effects = match ast.property_key_data(property.key(ast)) {
                        PropertyKeyData::IdentifierName(_) => false,
                        PropertyKeyData::Expr(key) => effects(key),
                    };
                    key_has_effects || effects(property.value(ast))
                }
                // Spread runs getters.
                ObjectPropertyKindData::SpreadElement(_) => true,
            }
        }),
        _ => true,
    }
}

/// The arguments of a call or `new` expression with a `/* #__PURE__ */`
/// annotation, which are its only side effects: the callee is not
/// evaluated when its value is unused. `None` for other expressions, and
/// for an annotated expression with a spread argument, which runs the
/// iterator protocol.
#[inline]
pub(super) fn pure_arguments(ast: &Ast<'_>, expr: Expr) -> Option<SubRange<Argument>> {
    let (arguments, is_pure) = match ast.expr_data(expr) {
        ExprData::CallExpression(call) if !call.optional(ast) => {
            (call.arguments(ast), call.pure(ast))
        }
        ExprData::NewExpression(new) => (new.arguments(ast), new.pure(ast)),
        _ => return None,
    };
    if !is_pure {
        return None;
    }
    arguments
        .iter()
        .all(|id| {
            matches!(
                ast.argument_data(ast.get_node_in_sub_range(id)),
                ArgumentData::Expr(_)
            )
        })
        .then_some(arguments)
}

/// Returns whether creating `class` runs code other than its heritage and
/// its computed keys, see `computed_keys`: decorators, the initializers of
/// static fields with side effects, which `effects` tells, or static
/// blocks; or whether it throws for a static member named `"prototype"`.
/// Methods and instance fields do not run when the class is created. Like
/// terser and swc, this assumes that the heritage is `null` or a
/// constructor whose `prototype` property is an object or `null` and runs
/// no code when it is read.
pub(super) fn class_members(ast: &Ast<'_>, class: Class, effects: &dyn Fn(Expr) -> bool) -> bool {
    !class.decorators(ast).is_empty()
        || class.body(ast).body(ast).iter().any(|id| {
            match ast.class_element_data(ast.get_node_in_sub_range(id)) {
                ClassElementData::MethodDefinition(method) => {
                    !method.decorators(ast).is_empty()
                        || method.r#static(ast) && prototype_key(ast, method.key(ast))
                }
                ClassElementData::PropertyDefinition(property) => {
                    !property.decorators(ast).is_empty()
                        || property.r#static(ast)
                            && (prototype_key(ast, property.key(ast))
                                || property.value(ast).is_some_and(effects))
                }
                ClassElementData::StaticBlock(block) => !block.body(ast).is_empty(),
                ClassElementData::TsMethodDefinition(_) | ClassElementData::TsIndexSignature(_) => {
                    false
                }
            }
        })
}

/// The computed keys of the members of `class`, in the order that creating
/// the class evaluates them, after its heritage. Private names are not
/// computed. Like terser and swc, this assumes that `ToPropertyKey` runs no
/// user code and does not throw, and that a key that is not a constant does
/// not name a static member `"prototype"`, so a key has only the side
/// effects of its expression, and removing an unused class keeps only these.
pub(super) fn computed_keys<'b>(
    ast: &'b Ast<'_>,
    class: Class,
) -> impl Iterator<Item = Expr> + use<'b> {
    class.body(ast).body(ast).iter().filter_map(move |id| {
        let key = match ast.class_element_data(ast.get_node_in_sub_range(id)) {
            ClassElementData::MethodDefinition(method) => method.key(ast),
            ClassElementData::PropertyDefinition(property) => property.key(ast),
            ClassElementData::StaticBlock(_)
            | ClassElementData::TsMethodDefinition(_)
            | ClassElementData::TsIndexSignature(_) => return None,
        };
        match ast.property_key_data(key) {
            PropertyKeyData::Expr(key)
                if !matches!(ast.expr_data(key), ExprData::PrivateIdentifier(_)) =>
            {
                Some(key)
            }
            _ => None,
        }
    })
}

/// Whether the side effects that removing a class keeps from `part`, its
/// heritage or one of its computed keys, run code other than reads. A class
/// runs these parts as strict code, so such code can run differently
/// outside the class in code that is not strict, as the function in
/// `class extends f(function () { return this; }) {}`.
pub(super) fn class_part_runs_code(ast: &Ast<'_>, part: Expr) -> bool {
    match ast.expr_data(part) {
        ExprData::IdentifierReference(_) => false,
        ExprData::ParenthesizedExpression(parenthesized) => {
            class_part_runs_code(ast, parenthesized.expression(ast))
        }
        ExprData::MemberExpression(member) => {
            let object = member.object(ast);
            // A read can call a getter that an object created in the
            // part defines, as in `({ get a() {} }).a`.
            !matches!(
                ast.expr_data(skip_parentheses(ast, object)),
                ExprData::IdentifierReference(_) | ExprData::MemberExpression(_)
            ) || class_part_runs_code(ast, object)
                || match ast.property_key_data(member.property(ast)) {
                    PropertyKeyData::IdentifierName(_) => false,
                    // `ToPropertyKey` can call a method that an object
                    // created in the key defines, as in `a[{ toString() {} }]`.
                    PropertyKeyData::Expr(key) => {
                        class_part_runs_code(ast, key)
                            || !matches!(
                                ast.expr_data(key),
                                ExprData::IdentifierReference(_) | ExprData::MemberExpression(_)
                            ) && Value::of(ast, key).is_none()
                    }
                }
        }
        ExprData::SequenceExpression(sequence) => sequence
            .expressions(ast)
            .iter()
            .any(|id| class_part_runs_code(ast, ast.get_node_in_sub_range(id))),
        _ => may_have_side_effects(ast, part),
    }
}

/// Whether `key` is a computed `"prototype"`. Creating a class with such a
/// static member throws.
fn prototype_key(ast: &Ast<'_>, key: PropertyKey) -> bool {
    matches!(ast.property_key_data(key), PropertyKeyData::Expr(key)
        if matches!(Value::of(ast, key), Some(Value::String(name)) if name.as_bytes() == b"prototype"))
}

#[cfg(test)]
mod tests {
    use swc_next_allocator::Allocator;

    use super::may_have_side_effects;
    use crate::compress::tests::{expression, parse};

    fn effects(source: &str) -> bool {
        let allocator = Allocator::new();
        let ast = parse(&allocator, source);
        may_have_side_effects(&ast, expression(&ast))
    }

    #[test]
    fn primitives() {
        assert!(!effects("(1, 'a', 1n, null, /a/)"));

        assert!(!effects("`a${1}${void 0}`"));

        assert!(effects("`${a}`"));

        assert!(!effects("void (!0, typeof 'a')"));

        assert!(!effects("-1 / 0"));

        assert!(effects("-a"));

        assert!(effects("1 + a"));

        assert!(effects("1 + 2 + 3"));

        assert!(!effects("1 === '' !== null"));

        assert!(effects("a === 1"));

        assert!(effects("delete 0"));

        assert!(!effects("0 ? 1 : 2 && null"));
    }

    #[test]
    fn references() {
        assert!(effects("x"));

        assert!(effects("this"));

        assert!(effects("f()"));

        assert!(effects("a.b"));
    }

    #[test]
    fn functions_and_classes() {
        assert!(!effects("(function () { run(); })"));

        assert!(!effects("() => run()"));

        assert!(!effects(
            "(class { a() { run(); } b = run(); static c = 1; #d; static [1] = 2; })"
        ));

        assert!(effects("(class extends a {})"));

        assert!(!effects("(class extends null {})"));

        assert!(effects("(class { static a = run(); })"));

        assert!(!effects("(class { [[]]() {} })"));

        assert!(effects("(class { [a()]() {} })"));

        assert!(effects("(class { static { run(); } })"));
    }

    #[test]
    fn literals() {
        assert!(!effects("[1, , []]"));

        assert!(effects("[...a]"));

        assert!(!effects(
            "({ a: 1, 'b': [], 1: 2, ['c']: 3, get d() {}, e() {} })"
        ));

        assert!(!effects("({ [[]]: 1 })"));

        assert!(effects("({ [k]: 1 })"));

        assert!(effects("({ a })"));

        assert!(effects("({ ...a })"));
    }
}
