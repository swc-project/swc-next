use super::*;
use swc_next_allocator::wtf8::{Wtf8, Wtf8Buf};

boxed!(Expr, Expression);
node!(BindingIdentifier, binding_identifier => Identifier {
    name; type_annotation = None,
    optional = None,
    decorators = None
});
node!(IdentifierName, identifier_name => Identifier {
    name; type_annotation = None,
    optional = None,
    decorators = None
});
node!(LabelIdentifier, label_identifier => Identifier {
    name; type_annotation = None,
    optional = None,
    decorators = None
});
node!(IdentifierReference, identifier_reference => Identifier {
    name; type_annotation = None,
    optional = None,
    decorators = None
});
node!(BooleanLiteral, boolean_literal => BooleanLiteral { value });
node!(NullLiteral, null_literal => NullLiteral {  });
impl Codec<b::NumericLiteral> for n::NumericLiteral {
    fn read(self, c: &Context) -> Result<b::NumericLiteral> {
        Ok(b::NumericLiteral {
            base: c.base(self),
            value: self.value(c.ast),
            extra: None,
        })
    }
    fn write(v: &b::NumericLiteral, c: &mut Context) -> Result<Self> {
        let raw = match c.original(&v.base) {
            Some(n::NodeKindData::NumericLiteral(n)) if n.value(c.ast) == v.value => n.raw(c.ast),
            _ => None,
        };
        Ok(c.ast.numeric_literal(span(&v.base), v.value, raw))
    }
}
node!(BigIntLiteral, big_int_literal => BigIntLiteral { value: raw });
node!(RegExpLiteral, reg_exp_literal => RegExpLiteral { pattern, flags });
node!(ThisExpression, this_expression => ThisExpression {  });
node!(Super, super_ => Super {  });
node!(MetaProperty, meta_property => MetaProperty { meta, property });
node!(ArrayExpression, array_expression => ArrayExpression { elements });
node!(ObjectExpression, object_expression => ObjectExpression { properties });
node!(SpreadElement, spread_element => SpreadElement { argument });
node!(SequenceExpression, sequence_expression => SequenceExpression { expressions });
node!(BinaryExpression, binary_expression => BinaryExpression { left, right, operator });
node!(LogicalExpression, logical_expression => LogicalExpression { left, right, operator });
node!(UnaryExpression, unary_expression => UnaryExpression { argument, operator; prefix = true });
node!(UpdateExpression, update_expression => UpdateExpression { argument, operator, prefix });
node!(AssignmentExpression, assignment_expression => AssignmentExpression { left, right, operator });
node!(ConditionalExpression, conditional_expression => ConditionalExpression { test, consequent, alternate });
node!(ParenthesizedExpression, parenthesized_expression => ParenthesizedExpression { expression });
node!(AwaitExpression, await_expression => AwaitExpression { argument });
node!(YieldExpression, yield_expression => YieldExpression { argument, delegate });
node!(TemplateLiteral, template_literal => TemplateLiteral { quasis, expressions });
impl Codec<b::TaggedTemplateExpression> for n::TaggedTemplateExpression {
    fn read(self, c: &Context) -> Result<b::TaggedTemplateExpression> {
        Ok(b::TaggedTemplateExpression {
            base: c.base(self),
            tag: self.tag(c.ast).read(c)?,
            quasi: self.quasi(c.ast).read(c)?,
            type_parameters: self.type_arguments(c.ast).read(c)?,
        })
    }
    fn write(v: &b::TaggedTemplateExpression, c: &mut Context) -> Result<Self> {
        let tag = Codec::write(&v.tag, c)?;
        let quasi = Codec::write(&v.quasi, c)?;
        let types = match c.typed_node(&v.base, n::NodeKind::TaggedTemplateExpression) {
            Some(n::NodeKindData::TaggedTemplateExpression(old)) => old.type_arguments(c.ast),
            _ => Codec::write(&v.type_parameters, c)?,
        };
        Ok(c.ast
            .tagged_template_expression(span(&v.base), tag, types, quasi))
    }
}
fn call_types(
    a: &Option<b::RawNode>,
    b: &Option<b::RawNode>,
    c: &mut Context,
) -> Result<Option<n::TsTypeParameterInstantiation>> {
    a.as_ref()
        .or(b.as_ref())
        .map(|v| Codec::write(v, c))
        .transpose()
}
impl Codec<b::NewExpression> for n::NewExpression {
    fn read(self, c: &Context) -> Result<b::NewExpression> {
        Ok(b::NewExpression {
            base: c.base(self),
            callee: self.callee(c.ast).read(c)?,
            arguments: self.arguments(c.ast).read(c)?,
            type_parameters: self.type_arguments(c.ast).read(c)?,
            type_arguments: None,
        })
    }
    fn write(v: &b::NewExpression, c: &mut Context) -> Result<Self> {
        let callee = Codec::write(&v.callee, c)?;
        let args = Codec::write(&v.arguments, c)?;
        let types = match c.typed_node(&v.base, n::NodeKind::NewExpression) {
            Some(n::NodeKindData::NewExpression(new)) => new.type_arguments(c.ast),
            _ => call_types(&v.type_parameters, &v.type_arguments, c)?,
        };
        Ok(c.ast.new_expression(span(&v.base), callee, types, args))
    }
}
impl Codec<b::MemberExpression> for n::MemberExpression {
    fn read(self, c: &Context) -> Result<b::MemberExpression> {
        Ok(b::MemberExpression {
            base: c.base(self),
            object: self.object(c.ast).read(c)?,
            property: self.property(c.ast).read(c)?,
            computed: self.computed(c.ast),
        })
    }
    fn write(v: &b::MemberExpression, c: &mut Context) -> Result<Self> {
        let obj = Codec::write(&v.object, c)?;
        let key = property_key(&v.property, v.computed, c)?;
        Ok(c.ast
            .member_expression(span(&v.base), obj, key, v.computed, false))
    }
}
node!(TsAsExpression, ts_as_expression => TSAsExpression { expression, type_annotation });
node!(TsSatisfiesExpression, ts_satisfies_expression => TSSatisfiesExpression { expression, type_annotation });
node!(TsNonNullExpression, ts_non_null_expression => TSNonNullExpression { expression });
node!(TsTypeAssertion, ts_type_assertion => TSTypeAssertion { type_annotation, expression });
node!(TsInstantiationExpression, ts_instantiation_expression => TSInstantiationExpression {
    expression,
    type_parameters: type_arguments
});
impl Codec<b::StringLiteral> for n::StringLiteral {
    fn read(self, c: &Context) -> Result<b::StringLiteral> {
        let s = c.ast.get_wtf8(self.value(c.ast));
        Ok(b::StringLiteral {
            base: c.base(self),
            value: match s.as_str() {
                Some(s) => s.into(),
                None => react_compiler_diagnostics::JsString::from_code_units(
                    s.to_ill_formed_utf16().collect(),
                ),
            },
        })
    }
    fn write(v: &b::StringLiteral, c: &mut Context) -> Result<Self> {
        if let Some(n::NodeKindData::StringLiteral(old)) = c.original(&v.base)
            && old.read(c)?.value == v.value
        {
            return Ok(old);
        }
        let value = if let Some(s) = v.value.as_str() {
            c.ast.add_wtf8(Wtf8::from_str(s))
        } else {
            c.ast
                .add_wtf8(&Wtf8Buf::from_ill_formed_utf16(&v.value.code_units()))
        };
        Ok(c.ast
            .string_literal(span(&v.base), value, c.ast.empty_utf8()))
    }
}
impl Codec<b::TemplateElement> for n::TemplateElement {
    fn read(self, c: &Context) -> Result<b::TemplateElement> {
        Ok(b::TemplateElement {
            base: c.base(self),
            value: b::TemplateElementValue {
                raw: self.raw(c.ast).read(c)?,
                cooked: (!self.is_cooked_undefined(c.ast)).then(|| {
                    c.ast
                        .get_wtf8(self.cooked(c.ast))
                        .to_string_lossy()
                        .into_owned()
                }),
            },
            tail: self.tail(c.ast),
        })
    }
    fn write(v: &b::TemplateElement, c: &mut Context) -> Result<Self> {
        let raw = c.ast.add_utf8(&v.value.raw);
        let cooked = c
            .ast
            .add_utf8(v.value.cooked.as_deref().unwrap_or_default());
        Ok(c.ast.template_element(
            span(&v.base),
            cooked.into(),
            raw,
            v.tail,
            v.value.cooked.is_none(),
        ))
    }
}
variants!(Expr, ExprData, expr_data => Expression {
    IdentifierReference => Identifier,
    ThisExpression => ThisExpression,
    Super => Super,
    MetaProperty => MetaProperty,
    StringLiteral => StringLiteral,
    NumericLiteral => NumericLiteral,
    BooleanLiteral => BooleanLiteral,
    NullLiteral => NullLiteral,
    BigIntLiteral => BigIntLiteral,
    RegExpLiteral => RegExpLiteral,
    TemplateLiteral => TemplateLiteral,
    BinaryExpression => BinaryExpression,
    LogicalExpression => LogicalExpression,
    UnaryExpression => UnaryExpression,
    UpdateExpression => UpdateExpression,
    AssignmentExpression => AssignmentExpression,
    ConditionalExpression => ConditionalExpression,
    SequenceExpression => SequenceExpression,
    NewExpression => NewExpression,
    TaggedTemplateExpression => TaggedTemplateExpression,
    ArrowFunctionExpression => ArrowFunctionExpression,
    ArrayExpression => ArrayExpression,
    ObjectExpression => ObjectExpression,
    ParenthesizedExpression => ParenthesizedExpression,
    Function => FunctionExpression,
    Class => ClassExpression,
    AwaitExpression => AwaitExpression,
    YieldExpression => YieldExpression,
    JsxElement => JSXElement,
    JsxFragment => JSXFragment,
    TsAsExpression => TSAsExpression,
    TsSatisfiesExpression => TSSatisfiesExpression,
    TsTypeAssertion => TSTypeAssertion
}; read_special, write_special);
fn read_special(v: n::ExprData, c: &Context) -> Result<b::Expression> {
    Ok(match v {
        n::ExprData::CallExpression(v) => read_spine(n::Expr::CallExpression(v), c)?,
        n::ExprData::MemberExpression(v) => read_spine(n::Expr::MemberExpression(v), c)?,
        n::ExprData::TsNonNullExpression(t) => b::Expression::TSNonNullExpression(t.read(c)?),
        n::ExprData::TsInstantiationExpression(t) => {
            b::Expression::TSInstantiationExpression(t.read(c)?)
        }
        n::ExprData::ChainExpression(v) => read_spine(v.expression(c.ast), c)?,
        n::ExprData::ImportExpression(v) => {
            let mut arguments = vec![v.source(c.ast).read(c)?];
            if let Some(opt) = v.options(c.ast) {
                arguments.push(opt.read(c)?)
            }
            b::Expression::CallExpression(b::CallExpression {
                base: c.base(v),
                callee: Box::new(b::Expression::Import(b::Import { base: c.base(v) })),
                arguments,
                type_parameters: None,
                type_arguments: None,
                optional: None,
            })
        }
        n::ExprData::PrivateIdentifier(v) => b::Expression::PrivateName(b::PrivateName {
            base: c.base(v),
            id: b::Identifier {
                base: c.base(v),
                name: v.name(c.ast).read(c)?,
                type_annotation: None,
                optional: None,
                decorators: None,
            },
        }),
        _ => return Err("unhandled expression"),
    })
}
fn plain_member_callee(expr: n::Expr, c: &Context) -> Option<(n::Expr, Vec<n::Expr>)> {
    match c.ast.expr_data(expr) {
        n::ExprData::MemberExpression(m) if !m.optional(c.ast) => Some((expr, Vec::new())),
        n::ExprData::ParenthesizedExpression(p) => {
            let (base, mut wrappers) = plain_member_callee(p.expression(c.ast), c)?;
            wrappers.push(expr);
            Some((base, wrappers))
        }
        n::ExprData::TsAsExpression(t) => {
            let (base, mut wrappers) = plain_member_callee(t.expression(c.ast), c)?;
            wrappers.push(expr);
            Some((base, wrappers))
        }
        n::ExprData::TsSatisfiesExpression(t) => {
            let (base, mut wrappers) = plain_member_callee(t.expression(c.ast), c)?;
            wrappers.push(expr);
            Some((base, wrappers))
        }
        n::ExprData::TsTypeAssertion(t) => {
            let (base, mut wrappers) = plain_member_callee(t.expression(c.ast), c)?;
            wrappers.push(expr);
            Some((base, wrappers))
        }
        n::ExprData::TsNonNullExpression(t) => {
            let (base, mut wrappers) = plain_member_callee(t.expression(c.ast), c)?;
            wrappers.push(expr);
            Some((base, wrappers))
        }
        n::ExprData::TsInstantiationExpression(t) => {
            let (base, mut wrappers) = plain_member_callee(t.expression(c.ast), c)?;
            wrappers.push(expr);
            Some((base, wrappers))
        }
        _ => None,
    }
}

fn ts_member_callee(expr: n::Expr, c: &Context) -> Option<(n::Expr, Vec<n::Expr>)> {
    match c.ast.expr_data(expr) {
        n::ExprData::MemberExpression(_) => Some((expr, Vec::new())),
        n::ExprData::TsAsExpression(t) => {
            let (base, mut wrappers) = ts_member_callee(t.expression(c.ast), c)?;
            wrappers.push(expr);
            Some((base, wrappers))
        }
        n::ExprData::TsSatisfiesExpression(t) => {
            let (base, mut wrappers) = ts_member_callee(t.expression(c.ast), c)?;
            wrappers.push(expr);
            Some((base, wrappers))
        }
        n::ExprData::TsTypeAssertion(t) => {
            let (base, mut wrappers) = ts_member_callee(t.expression(c.ast), c)?;
            wrappers.push(expr);
            Some((base, wrappers))
        }
        n::ExprData::TsNonNullExpression(t) => {
            let (base, mut wrappers) = ts_member_callee(t.expression(c.ast), c)?;
            wrappers.push(expr);
            Some((base, wrappers))
        }
        n::ExprData::TsInstantiationExpression(t) => {
            let (base, mut wrappers) = ts_member_callee(t.expression(c.ast), c)?;
            wrappers.push(expr);
            Some((base, wrappers))
        }
        _ => None,
    }
}

fn normalize_member_callee(expr: n::Expr, c: &Context) -> (n::Expr, Vec<n::Expr>) {
    plain_member_callee(expr, c)
        .or_else(|| ts_member_callee(expr, c))
        .unwrap_or((expr, Vec::new()))
}

fn read_spine(v: n::Expr, c: &Context) -> Result<b::Expression> {
    // Only the callee/object spine shares the short circuit. Parentheses,
    // nested ChainExpressions, argument lists and computed keys are boundaries.
    let mut links = Vec::new();
    let mut head = v;
    loop {
        let link = c.ast.expr_data(head);
        let next = match link {
            n::ExprData::MemberExpression(m) => m.object(c.ast),
            n::ExprData::CallExpression(m) => {
                let callee = m.callee(c.ast);
                let (normalized, wrappers) = normalize_member_callee(callee, c);
                if !wrappers.is_empty() {
                    c.callee_wrappers
                        .borrow_mut()
                        .insert(m.node_id().raw(), wrappers);
                }
                normalized
            }
            n::ExprData::TsNonNullExpression(t) => t.expression(c.ast),
            n::ExprData::TsInstantiationExpression(t) => t.expression(c.ast),
            _ => break,
        };
        head = next;
        links.push(link);
    }
    let mut value: b::Expression = head.read(c)?;
    let mut chained = false;
    for link in links.into_iter().rev() {
        value = match link {
            n::ExprData::MemberExpression(m) => {
                let optional = m.optional(c.ast);
                chained |= optional;
                let base = c.base(m);
                let object = Box::new(value);
                let property = m.property(c.ast).read(c)?;
                let computed = m.computed(c.ast);
                if chained {
                    b::Expression::OptionalMemberExpression(b::OptionalMemberExpression {
                        base,
                        object,
                        property,
                        computed,
                        optional,
                    })
                } else {
                    b::Expression::MemberExpression(b::MemberExpression {
                        base,
                        object,
                        property,
                        computed,
                    })
                }
            }
            n::ExprData::CallExpression(m) => {
                let optional = m.optional(c.ast);
                chained |= optional;
                let base = c.base(m);
                let callee = Box::new(value);
                let arguments = m.arguments(c.ast).read(c)?;
                let type_parameters = m.type_arguments(c.ast).read(c)?;
                if chained {
                    b::Expression::OptionalCallExpression(b::OptionalCallExpression {
                        base,
                        callee,
                        arguments,
                        optional,
                        type_parameters,
                        type_arguments: None,
                    })
                } else {
                    b::Expression::CallExpression(b::CallExpression {
                        base,
                        callee,
                        arguments,
                        optional: None,
                        type_parameters,
                        type_arguments: None,
                    })
                }
            }
            n::ExprData::TsNonNullExpression(t) => {
                b::Expression::TSNonNullExpression(b::TSNonNullExpression {
                    base: c.base(t),
                    expression: Box::new(value),
                })
            }
            n::ExprData::TsInstantiationExpression(t) => {
                b::Expression::TSInstantiationExpression(b::TSInstantiationExpression {
                    base: c.base(t),
                    expression: Box::new(value),
                    type_parameters: t.type_arguments(c.ast).read(c)?,
                })
            }
            _ => unreachable!(),
        };
    }
    Ok(value)
}
fn write_spine(v: &b::Expression, c: &mut Context) -> Result<n::Expr> {
    use b::Expression as E;
    let mut links = Vec::new();
    let mut head = v;
    loop {
        let child = match head {
            E::MemberExpression(m) => &m.object,
            E::OptionalMemberExpression(m) => &m.object,
            E::CallExpression(m) if !matches!(*m.callee, E::Import(_)) => &m.callee,
            E::OptionalCallExpression(m) => &m.callee,
            E::TSNonNullExpression(t) => &t.expression,
            E::TSInstantiationExpression(t) => &t.expression,
            _ => break,
        };
        links.push(head);
        head = child;
    }
    let mut inner = n::Expr::write(head, c)?;
    let mut chained = false;
    for link in links.into_iter().rev() {
        // An ordinary member/call following a Babel optional subtree starts
        // a new chain, e.g. `(obj?.x).y`. A TS postfix wrapper does not.
        if chained && matches!(link, E::MemberExpression(_) | E::CallExpression(_)) {
            inner = n::Expr::ChainExpression(c.ast.chain_expression(inner.span(c.ast), inner));
            chained = false;
        }
        inner = match link {
            E::MemberExpression(m) => {
                write_member(&m.base, inner, &m.property, m.computed, false, c)?
            }
            E::OptionalMemberExpression(m) => {
                chained = true;
                write_member(&m.base, inner, &m.property, m.computed, m.optional, c)?
            }
            E::CallExpression(m) => {
                let callee = restore_callee(&m.base, inner, c)?;
                write_call(
                    &m.base,
                    callee,
                    &m.arguments,
                    m.optional.unwrap_or(false),
                    m.type_parameters.as_ref().or(m.type_arguments.as_ref()),
                    c,
                )?
            }
            E::OptionalCallExpression(m) => {
                chained = true;
                let callee = restore_callee(&m.base, inner, c)?;
                write_call(
                    &m.base,
                    callee,
                    &m.arguments,
                    m.optional,
                    m.type_parameters.as_ref().or(m.type_arguments.as_ref()),
                    c,
                )?
            }
            E::TSNonNullExpression(t) => {
                n::Expr::TsNonNullExpression(c.ast.ts_non_null_expression(span(&t.base), inner))
            }
            E::TSInstantiationExpression(t) => {
                let types = Codec::write(&t.type_parameters, c)?;
                n::Expr::TsInstantiationExpression(c.ast.ts_instantiation_expression(
                    span(&t.base),
                    inner,
                    types,
                ))
            }
            _ => unreachable!(),
        };
    }
    Ok(if chained {
        n::Expr::ChainExpression(c.ast.chain_expression(inner.span(c.ast), inner))
    } else {
        inner
    })
}

fn restore_callee(base: &BaseNode, inner: n::Expr, c: &mut Context) -> Result<n::Expr> {
    let wrappers = base
        .node_id
        .and_then(|id| c.callee_wrappers.borrow().get(&id).cloned());
    let Some(wrappers) = wrappers else {
        return Ok(inner);
    };
    let mut expr = inner;
    for wrapper in wrappers {
        expr = match c.ast.expr_data(wrapper) {
            n::ExprData::ParenthesizedExpression(p) => n::Expr::ParenthesizedExpression(
                c.ast.parenthesized_expression(p.span(c.ast), expr),
            ),
            n::ExprData::TsAsExpression(t) => n::Expr::TsAsExpression(c.ast.ts_as_expression(
                t.span(c.ast),
                expr,
                t.type_annotation(c.ast),
            )),
            n::ExprData::TsSatisfiesExpression(t) => n::Expr::TsSatisfiesExpression(
                c.ast
                    .ts_satisfies_expression(t.span(c.ast), expr, t.type_annotation(c.ast)),
            ),
            n::ExprData::TsTypeAssertion(t) => n::Expr::TsTypeAssertion(c.ast.ts_type_assertion(
                t.span(c.ast),
                t.type_annotation(c.ast),
                expr,
            )),
            n::ExprData::TsNonNullExpression(t) => {
                n::Expr::TsNonNullExpression(c.ast.ts_non_null_expression(t.span(c.ast), expr))
            }
            n::ExprData::TsInstantiationExpression(t) => n::Expr::TsInstantiationExpression(
                c.ast
                    .ts_instantiation_expression(t.span(c.ast), expr, t.type_arguments(c.ast)),
            ),
            _ => unreachable!(),
        };
    }
    Ok(expr)
}

fn write_member(
    base: &BaseNode,
    object: n::Expr,
    property: &b::Expression,
    computed: bool,
    optional: bool,
    c: &mut Context,
) -> Result<n::Expr> {
    let key = property_key(property, computed, c)?;
    Ok(n::Expr::MemberExpression(c.ast.member_expression(
        span(base),
        object,
        key,
        computed,
        optional,
    )))
}

fn write_call(
    base: &BaseNode,
    callee: n::Expr,
    arguments: &Vec<b::Expression>,
    optional: bool,
    types: Option<&b::RawNode>,
    c: &mut Context,
) -> Result<n::Expr> {
    let args = Codec::write(arguments, c)?;
    let (types, pure) = match c.typed_node(base, n::NodeKind::CallExpression) {
        Some(n::NodeKindData::CallExpression(old)) => (old.type_arguments(c.ast), old.pure(c.ast)),
        _ => (types.map(|v| Codec::write(v, c)).transpose()?, false),
    };
    Ok(n::Expr::CallExpression(c.ast.call_expression(
        span(base),
        callee,
        types,
        args,
        optional,
        pure,
    )))
}
fn write_special(v: &b::Expression, c: &mut Context) -> Result<n::Expr> {
    Ok(match v {
        b::Expression::CallExpression(call) if matches!(*call.callee, b::Expression::Import(_)) => {
            let mut args = call.arguments.iter();
            let source = n::Expr::write(args.next().ok_or("missing import source")?, c)?;
            let opt = args.next().map(|e| n::Expr::write(e, c)).transpose()?;
            let (phase, sync) = match c.original(&call.base) {
                Some(n::NodeKindData::ImportExpression(old)) => (old.phase(c.ast), old.sync(c.ast)),
                _ => (None, false),
            };
            n::Expr::ImportExpression(c.ast.import_expression(
                span(&call.base),
                source,
                opt,
                phase,
                sync,
            ))
        }
        b::Expression::MemberExpression(_)
        | b::Expression::CallExpression(_)
        | b::Expression::OptionalMemberExpression(_)
        | b::Expression::OptionalCallExpression(_)
        | b::Expression::TSNonNullExpression(_)
        | b::Expression::TSInstantiationExpression(_) => write_spine(v, c)?,
        b::Expression::PrivateName(v) => {
            let name = c.ast.add_utf8(&v.id.name);
            n::Expr::PrivateIdentifier(c.ast.private_identifier(span(&v.base), name))
        }
        _ => return Err("invalid compiler expression"),
    })
}
impl Codec<Box<b::Expression>> for n::PropertyKey {
    fn read(self, c: &Context) -> Result<Box<b::Expression>> {
        Ok(Box::new(match c.ast.property_key_data(self) {
            n::PropertyKeyData::IdentifierName(k) => b::Expression::Identifier(k.read(c)?),
            n::PropertyKeyData::Expr(e) => e.read(c)?,
        }))
    }
    fn write(v: &Box<b::Expression>, c: &mut Context) -> Result<Self> {
        property_key(v, false, c)
    }
}
fn object_key(key: n::PropertyKey, computed: bool, c: &Context) -> Result<Box<b::Expression>> {
    let key: Box<b::Expression> = key.read(c)?;
    if computed && let b::Expression::StringLiteral(lit) = &*key {
        let base = lit.base.clone();
        return Ok(Box::new(b::Expression::ParenthesizedExpression(
            b::ParenthesizedExpression {
                base,
                expression: key,
            },
        )));
    }
    Ok(key)
}

pub(super) fn property_key(
    v: &b::Expression,
    computed: bool,
    c: &mut Context,
) -> Result<n::PropertyKey> {
    if !computed && let b::Expression::Identifier(i) = v {
        Ok(n::PropertyKey::IdentifierName(n::IdentifierName::write(
            i, c,
        )?))
    } else {
        Ok(n::PropertyKey::Expr(n::Expr::write(v, c)?))
    }
}
impl Codec<b::Expression> for n::Argument {
    fn read(self, c: &Context) -> Result<b::Expression> {
        match c.ast.argument_data(self) {
            n::ArgumentData::Expr(e) => e.read(c),
            n::ArgumentData::SpreadElement(e) => Ok(b::Expression::SpreadElement(e.read(c)?)),
        }
    }
    fn write(v: &b::Expression, c: &mut Context) -> Result<Self> {
        Ok(if let b::Expression::SpreadElement(v) = v {
            n::Argument::SpreadElement(n::SpreadElement::write(v, c)?)
        } else {
            n::Argument::Expr(n::Expr::write(v, c)?)
        })
    }
}
impl Codec<Box<b::Expression>> for n::SimpleAssignmentTarget {
    fn read(self, c: &Context) -> Result<Box<b::Expression>> {
        n::Expr::checked(self.node_id(), c)?.read(c)
    }
    fn write(v: &Box<b::Expression>, c: &mut Context) -> Result<Self> {
        let e = n::Expr::write(&**v, c)?;
        Self::checked(e.node_id(), c)
    }
}

macro_rules! operator {
    ($n:ident, $b:ident { $($next:ident => $babel:ident),* }) => {
        impl Codec<b::$b> for n::$n {
            fn read(self, _: &Context) -> Result<b::$b> {
                Ok(match self { $(Self::$next => b::$b::$babel,)* })
            }
            fn write(v: &b::$b, _: &mut Context) -> Result<Self> {
                #[allow(unreachable_patterns)]
                match v {
                    $(b::$b::$babel => Ok(Self::$next),)*
                    _ => Err("invalid operator"),
                }
            }
        }
    };
}
operator!(BinaryOperator, BinaryOperator {
    Equal => Eq,
    NotEqual => Neq,
    StrictEqual => StrictEq,
    StrictNotEqual => StrictNeq,
    LessThan => Lt,
    LessThanOrEqual => Lte,
    GreaterThan => Gt,
    GreaterThanOrEqual => Gte,
    Add => Add,
    Subtract => Sub,
    Multiply => Mul,
    Divide => Div,
    Modulo => Rem,
    Exponent => Exp,
    BitwiseOr => BitOr,
    BitwiseXor => BitXor,
    BitwiseAnd => BitAnd,
    LeftShift => Shl,
    RightShift => Shr,
    UnsignedRightShift => UShr,
    In => In,
    Instanceof => Instanceof
});
operator!(LogicalOperator, LogicalOperator { And => And, Or => Or, NullishCoalescing => NullishCoalescing });
operator!(UnaryOperator, UnaryOperator {
    Negate => Neg,
    Positive => Plus,
    LogicalNot => Not,
    BitwiseNot => BitNot,
    Typeof => TypeOf,
    Void => Void,
    Delete => Delete
});
operator!(AssignmentOperator, AssignmentOperator {
    Assign => Assign,
    AddAssign => AddAssign,
    SubtractAssign => SubAssign,
    MultiplyAssign => MulAssign,
    DivideAssign => DivAssign,
    ModuloAssign => RemAssign,
    ExponentAssign => ExpAssign,
    LeftShiftAssign => ShlAssign,
    RightShiftAssign => ShrAssign,
    UnsignedRightShiftAssign => UShrAssign,
    BitwiseOrAssign => BitOrAssign,
    BitwiseXorAssign => BitXorAssign,
    BitwiseAndAssign => BitAndAssign,
    LogicalOrAssign => OrAssign,
    LogicalAndAssign => AndAssign,
    NullishAssign => NullishAssign
});
operator!(UpdateOperator, UpdateOperator { Increment => Increment, Decrement => Decrement });
operator!(VariableKind, VariableDeclarationKind {
    Var => Var,
    Let => Let,
    Const => Const,
    Using => Using,
    AwaitUsing => AwaitUsing
});
impl Codec<b::ObjectExpressionProperty> for n::ObjectPropertyKind {
    fn read(self, c: &Context) -> Result<b::ObjectExpressionProperty> {
        use b::ObjectExpressionProperty as P;
        Ok(match c.ast.object_property_kind_data(self) {
            n::ObjectPropertyKindData::SpreadElement(s) => P::SpreadElement(s.read(c)?),
            n::ObjectPropertyKindData::ObjectProperty(p) => {
                let key = object_key(p.key(c.ast), p.computed(c.ast), c)?;
                if p.method(c.ast) || p.kind(c.ast) != n::PropertyKind::Init {
                    let n::ExprData::Function(f) = c.ast.expr_data(p.value(c.ast)) else {
                        return Err("invalid method");
                    };
                    P::ObjectMethod(b::ObjectMethod {
                        base: c.base(f),
                        key,
                        computed: p.computed(c.ast),
                        kind: match p.kind(c.ast) {
                            n::PropertyKind::Init => b::ObjectMethodKind::Method,
                            n::PropertyKind::Get => b::ObjectMethodKind::Get,
                            n::PropertyKind::Set => b::ObjectMethodKind::Set,
                        },
                        method: p.method(c.ast),
                        params: f.params(c.ast).read(c)?,
                        body: f.body(c.ast).read(c)?,
                        id: None,
                        generator: f.generator(c.ast),
                        is_async: f.r#async(c.ast),
                        decorators: None,
                        return_type: f.return_type(c.ast).read(c)?,
                        type_parameters: f.type_parameters(c.ast).read(c)?,
                        predicate: None,
                    })
                } else {
                    let mut computed = p.computed(c.ast);
                    let mut shorthand = p.shorthand(c.ast);
                    let mut key = key;
                    let value: Box<b::Expression> = p.value(c.ast).read(c)?;
                    if let b::Expression::Identifier(ident) = &*key
                        && ident.name == "__proto__"
                    {
                        if shorthand {
                            let base = ident.base.clone();
                            let literal = b::Expression::StringLiteral(b::StringLiteral {
                                base: base.clone(),
                                value: "__proto__".into(),
                            });
                            key = Box::new(b::Expression::ParenthesizedExpression(
                                b::ParenthesizedExpression {
                                    base,
                                    expression: Box::new(literal),
                                },
                            ));
                            computed = true;
                            shorthand = false;
                        } else if !computed {
                            key = Box::new(b::Expression::StringLiteral(b::StringLiteral {
                                base: ident.base.clone(),
                                value: "__proto__".into(),
                            }));
                        }
                    }
                    P::ObjectProperty(b::ObjectProperty {
                        base: c.base(p),
                        key,
                        value,
                        computed,
                        shorthand,
                        method: Some(false),
                        decorators: None,
                    })
                }
            }
        })
    }
    fn write(v: &b::ObjectExpressionProperty, c: &mut Context) -> Result<Self> {
        use b::ObjectExpressionProperty as P;
        Ok(match v {
            P::SpreadElement(s) => {
                n::ObjectPropertyKind::SpreadElement(n::SpreadElement::write(s, c)?)
            }
            P::ObjectProperty(p) => {
                let key = property_key(&p.key, p.computed, c)?;
                let val = Codec::write(&p.value, c)?;
                n::ObjectPropertyKind::ObjectProperty(c.ast.object_property(
                    span(&p.base),
                    key,
                    val,
                    n::PropertyKind::Init,
                    false,
                    p.shorthand,
                    p.computed,
                ))
            }
            P::ObjectMethod(m) => {
                let key = property_key(&m.key, m.computed, c)?;
                let params = patterns::write_params(
                    &m.params,
                    n::FormalParameterKind::UniqueFormalParameters,
                    c,
                )?;
                let body = Codec::write(&m.body, c)?;
                let (this, ty, ret) = match c.typed_node(&m.base, n::NodeKind::Function) {
                    Some(n::NodeKindData::Function(f)) => {
                        super::statements::restore_params(f.params(c.ast), params, c.ast);
                        (
                            f.this_param(c.ast),
                            f.type_parameters(c.ast),
                            f.return_type(c.ast),
                        )
                    }
                    _ => (
                        None,
                        Codec::write(&m.type_parameters, c)?,
                        Codec::write(&m.return_type, c)?,
                    ),
                };
                let f = c.ast.function(
                    span(&m.base),
                    n::FunctionType::FunctionExpression,
                    None,
                    ty,
                    this,
                    params,
                    ret,
                    body,
                    m.generator,
                    m.is_async,
                );
                let kind = match m.kind {
                    b::ObjectMethodKind::Method => n::PropertyKind::Init,
                    b::ObjectMethodKind::Get => n::PropertyKind::Get,
                    b::ObjectMethodKind::Set => n::PropertyKind::Set,
                };
                n::ObjectPropertyKind::ObjectProperty(c.ast.object_property(
                    span(&m.base),
                    key,
                    n::Expr::Function(f),
                    kind,
                    m.method,
                    false,
                    m.computed,
                ))
            }
        })
    }
}
