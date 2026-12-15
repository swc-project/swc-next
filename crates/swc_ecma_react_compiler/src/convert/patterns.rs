use super::expressions::property_key;
use super::*;
boxed!(BindingPattern, PatternLike);
boxed!(AssignmentTarget, PatternLike);
node!(AssignmentPattern, assignment_pattern => AssignmentPattern {
    left,
    right; type_annotation = None,
    decorators = None
});
node!(BindingRestElement, binding_rest_element => RestElement {
    argument; type_annotation = None,
    decorators = None
});
impl Codec<b::PatternLike> for n::BindingPattern {
    fn read(self, c: &Context) -> Result<b::PatternLike> {
        use n::NodeKindData as K;
        Ok(match c.ast.kind_data(self.node_id()) {
            K::BindingIdentifier(i) => b::PatternLike::Identifier(i.read(c)?),
            K::IdentifierReference(i) => b::PatternLike::Identifier(i.read(c)?),
            K::MemberExpression(i) => b::PatternLike::MemberExpression(i.read(c)?),
            K::AssignmentPattern(i) => b::PatternLike::AssignmentPattern(i.read(c)?),
            K::BindingRestElement(i) => b::PatternLike::RestElement(i.read(c)?),
            K::ArrayPattern(i) => b::PatternLike::ArrayPattern(i.read(c)?),
            K::ObjectPattern(i) => b::PatternLike::ObjectPattern(i.read(c)?),
            K::TsAsExpression(i) => b::PatternLike::TSAsExpression(i.read(c)?),
            K::TsNonNullExpression(i) => b::PatternLike::TSNonNullExpression(i.read(c)?),
            K::TsTypeAssertion(i) => b::PatternLike::TSTypeAssertion(i.read(c)?),
            K::TsSatisfiesExpression(i) => b::PatternLike::TSSatisfiesExpression(i.read(c)?),
            _ => return Err("invalid binding pattern"),
        })
    }
    fn write(v: &b::PatternLike, c: &mut Context) -> Result<Self> {
        write_pattern(v, false, c)
    }
}
fn write_pattern(
    v: &b::PatternLike,
    assignment: bool,
    c: &mut Context,
) -> Result<n::BindingPattern> {
    use b::PatternLike as P;
    let id = match v {
        P::Identifier(i) if assignment => n::IdentifierReference::write(i, c)?.node_id(),
        P::Identifier(i) => n::BindingIdentifier::write(i, c)?.node_id(),
        P::MemberExpression(i) => n::MemberExpression::write(i, c)?.node_id(),
        P::TSAsExpression(i) => n::TsAsExpression::write(i, c)?.node_id(),
        P::TSNonNullExpression(i) => n::TsNonNullExpression::write(i, c)?.node_id(),
        P::TSTypeAssertion(i) => n::TsTypeAssertion::write(i, c)?.node_id(),
        P::TSSatisfiesExpression(i) => n::TsSatisfiesExpression::write(i, c)?.node_id(),
        P::ObjectPattern(i) => write_object(i, assignment, c)?.node_id(),
        P::ArrayPattern(i) => write_array(i, assignment, c)?.node_id(),
        P::AssignmentPattern(i) => {
            let left = write_pattern(&i.left, assignment, c)?;
            let right = n::Expr::write(&*i.right, c)?;
            c.ast
                .assignment_pattern(span(&i.base), left, right)
                .node_id()
        }
        P::RestElement(i) => write_rest(i, assignment, c)?.node_id(),
        _ => return Err("Flow pattern in compiler output"),
    };
    n::BindingPattern::checked(id, c)
}
fn write_rest(v: &b::RestElement, a: bool, c: &mut Context) -> Result<n::BindingRestElement> {
    let arg = write_pattern(&v.argument, a, c)?;
    Ok(c.ast.binding_rest_element(span(&v.base), arg))
}
impl Codec<b::PatternLike> for n::AssignmentTarget {
    fn read(self, c: &Context) -> Result<b::PatternLike> {
        n::BindingPattern::checked(self.node_id(), c)?.read(c)
    }
    fn write(v: &b::PatternLike, c: &mut Context) -> Result<Self> {
        let p = write_pattern(v, true, c)?;
        Self::checked(p.node_id(), c)
    }
}
impl Codec<b::ArrayPattern> for n::ArrayPattern {
    fn read(self, c: &Context) -> Result<b::ArrayPattern> {
        let mut elements: Vec<_> = self.elements(c.ast).read(c)?;
        if let Some(rest) = self.rest(c.ast) {
            elements.push(Some(b::PatternLike::RestElement(rest.read(c)?)))
        }
        Ok(b::ArrayPattern {
            base: c.base(self),
            elements,
            type_annotation: None,
            decorators: None,
        })
    }
    fn write(v: &b::ArrayPattern, c: &mut Context) -> Result<Self> {
        write_array(v, false, c)
    }
}
fn write_array(v: &b::ArrayPattern, a: bool, c: &mut Context) -> Result<n::ArrayPattern> {
    let mut items = Vec::new();
    let mut rest = None;
    for e in &v.elements {
        if let Some(b::PatternLike::RestElement(r)) = e {
            rest = Some(write_rest(r, a, c)?)
        } else {
            items.push(e.as_ref().map(|p| write_pattern(p, a, c)).transpose()?);
        }
    }
    let items = c.ast.add_sub_range(items);
    Ok(c.ast.array_pattern(span(&v.base), items, rest))
}
impl Codec<b::ObjectPattern> for n::ObjectPattern {
    fn read(self, c: &Context) -> Result<b::ObjectPattern> {
        let mut properties = Vec::new();
        for s in self.properties(c.ast).iter() {
            let p = c.ast.get_node_in_sub_range(s);
            properties.push(b::ObjectPatternProperty::ObjectProperty(
                b::ObjectPatternProp {
                    base: c.base(p),
                    key: p.key(c.ast).read(c)?,
                    value: p.value(c.ast).read(c)?,
                    computed: p.computed(c.ast),
                    shorthand: p.shorthand(c.ast),
                    decorators: None,
                    method: None,
                },
            ));
        }
        if let Some(r) = self.rest(c.ast) {
            properties.push(b::ObjectPatternProperty::RestElement(r.read(c)?))
        }
        Ok(b::ObjectPattern {
            base: c.base(self),
            properties,
            type_annotation: None,
            decorators: None,
        })
    }
    fn write(v: &b::ObjectPattern, c: &mut Context) -> Result<Self> {
        write_object(v, false, c)
    }
}
fn write_object(v: &b::ObjectPattern, a: bool, c: &mut Context) -> Result<n::ObjectPattern> {
    let mut props = Vec::new();
    let mut rest = None;
    for item in &v.properties {
        match item {
            b::ObjectPatternProperty::ObjectProperty(p) => {
                let key = property_key(&p.key, p.computed, c)?;
                let value = write_pattern(&p.value, a, c)?;
                props.push(c.ast.binding_property(
                    span(&p.base),
                    key,
                    value,
                    p.shorthand,
                    p.computed,
                ));
            }
            b::ObjectPatternProperty::RestElement(r) => rest = Some(write_rest(r, a, c)?),
        }
    }
    let props = c.ast.add_sub_range(props);
    Ok(c.ast.object_pattern(span(&v.base), props, rest))
}
fn annotation_mut(p: &mut b::PatternLike) -> Option<&mut Option<b::RawNode>> {
    match p {
        b::PatternLike::Identifier(i) => Some(&mut i.type_annotation),
        b::PatternLike::ObjectPattern(i) => Some(&mut i.type_annotation),
        b::PatternLike::ArrayPattern(i) => Some(&mut i.type_annotation),
        _ => None,
    }
}
pub(super) fn annotate(
    p: &mut b::PatternLike,
    t: Option<n::TsTypeAnnotation>,
    c: &Context,
) -> Result<()> {
    if let Some(dest) = annotation_mut(p) {
        *dest = t.read(c)?
    }
    Ok(())
}
pub(super) fn annotation(
    p: &b::PatternLike,
    c: &mut Context,
) -> Result<Option<n::TsTypeAnnotation>> {
    let t = match p {
        b::PatternLike::Identifier(i) => &i.type_annotation,
        b::PatternLike::ObjectPattern(i) => &i.type_annotation,
        b::PatternLike::ArrayPattern(i) => &i.type_annotation,
        _ => return Ok(None),
    };
    Codec::write(t, c)
}
impl Codec<Vec<b::PatternLike>> for n::FormalParameters {
    fn read(self, c: &Context) -> Result<Vec<b::PatternLike>> {
        let mut params = Vec::new();
        for s in self.items(c.ast).iter() {
            let n::FormalParameterItemData::FormalParameter(p) = c
                .ast
                .formal_parameter_item_data(c.ast.get_node_in_sub_range(s))
            else {
                return Err("TS parameter property outside a preserved class");
            };
            let mut value: b::PatternLike = n::BindingPattern::from(p.pattern(c.ast)).read(c)?;
            annotate(&mut value, p.type_annotation(c.ast), c)?;
            if let b::PatternLike::Identifier(i) = &mut value {
                i.optional = Some(p.optional(c.ast))
            };
            if let Some(e) = p.initializer(c.ast) {
                value = b::PatternLike::AssignmentPattern(b::AssignmentPattern {
                    base: c.base(p),
                    left: Box::new(value),
                    right: e.read(c)?,
                    type_annotation: None,
                    decorators: None,
                })
            }
            params.push(value)
        }
        if let Some(r) = self.rest(c.ast) {
            params.push(b::PatternLike::RestElement(b::RestElement {
                base: c.base(r),
                argument: n::BindingPattern::from(r.argument(c.ast)).read(c)?,
                type_annotation: r.type_annotation(c.ast).read(c)?,
                decorators: None,
            }))
        }
        Ok(params)
    }
    fn write(v: &Vec<b::PatternLike>, c: &mut Context) -> Result<Self> {
        write_params(v, n::FormalParameterKind::FormalParameters, c)
    }
}
pub(super) fn write_params(
    v: &[b::PatternLike],
    kind: n::FormalParameterKind,
    c: &mut Context,
) -> Result<n::FormalParameters> {
    let mut items = Vec::new();
    let mut rest = None;
    for p in v {
        let (p, init) = if let b::PatternLike::AssignmentPattern(a) = p {
            (&*a.left, Some(n::Expr::write(&*a.right, c)?))
        } else {
            (p, None)
        };
        if let b::PatternLike::RestElement(r) = p {
            let binding = write_pattern(&r.argument, false, c)?;
            let pat = n::FormalParameterPattern::checked(binding.node_id(), c)?;
            let ty = Codec::write(&r.type_annotation, c)?;
            rest = Some(
                c.ast
                    .formal_parameter_rest(span(&r.base), n::SubRange::empty(), pat, ty),
            );
        } else {
            let binding = write_pattern(p, false, c)?;
            let pat = n::FormalParameterPattern::checked(binding.node_id(), c)?;
            let ty = annotation(p, c)?;
            let optional = matches!(p,b::PatternLike::Identifier(i) if i.optional==Some(true));
            items.push(n::FormalParameterItem::FormalParameter(
                c.ast.formal_parameter(
                    pat.span(c.ast),
                    n::SubRange::empty(),
                    pat,
                    ty,
                    init,
                    optional,
                ),
            ));
        }
    }
    let items = c.ast.add_sub_range(items);
    Ok(c.ast.formal_parameters(n::DUMMY_SP, items, rest, kind))
}
