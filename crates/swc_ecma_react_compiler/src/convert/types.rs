use super::*;
use serde_json::{Value, json};

// The compiler models type syntax as opaque Babel nodes. Keep the Next id so
// even syntax the compiler does not inspect survives the round trip exactly.
fn raw(c: &Context, id: n::NodeId) -> Result<Value> {
    use n::NodeKindData as K;
    let span = c.ast.span(id);
    let mut value = json!({"_nodeId": id.raw(), "start": span.start, "end": span.end});
    let tag = match c.ast.kind_data(id) {
        K::IdentifierReference(i) => {
            value["name"] = json!(c.ast.get_utf8(i.name(c.ast)));
            "Identifier"
        }
        K::IdentifierName(i) => {
            value["name"] = json!(c.ast.get_utf8(i.name(c.ast)));
            "Identifier"
        }
        K::BindingIdentifier(i) => {
            value["name"] = json!(c.ast.get_utf8(i.name(c.ast)));
            "Identifier"
        }
        K::TsTypeAnnotation(t) => {
            value["typeAnnotation"] = raw(c, t.type_annotation(c.ast).node_id())?;
            "TSTypeAnnotation"
        }
        K::TsParenthesizedType(t) => {
            value["typeAnnotation"] = raw(c, t.type_annotation(c.ast).node_id())?;
            "TSParenthesizedType"
        }
        K::TsTypeOperator(t) => {
            value["operator"] = json!(t.operator(c.ast).as_str());
            value["typeAnnotation"] = raw(c, t.type_annotation(c.ast).node_id())?;
            "TSTypeOperator"
        }
        K::TsIndexedAccessType(t) => {
            value["objectType"] = raw(c, t.object_type(c.ast).node_id())?;
            value["indexType"] = raw(c, t.index_type(c.ast).node_id())?;
            "TSIndexedAccessType"
        }
        K::TsTypeQuery(t) => {
            value["exprName"] = raw(c, t.expr_name(c.ast).node_id())?;
            if let Some(a) = t.type_arguments(c.ast) {
                value["typeParameters"] = raw(c, a.node_id())?;
            }
            "TSTypeQuery"
        }
        K::TsLiteralType(t) => {
            value["literal"] = raw(c, t.literal(c.ast).node_id())?;
            "TSLiteralType"
        }
        K::NumericLiteral(t) => {
            value["value"] = json!(t.value(c.ast));
            "NumericLiteral"
        }
        K::StringLiteral(t) => {
            value["value"] = json!(c.ast.get_wtf8(t.value(c.ast)).to_string_lossy());
            "StringLiteral"
        }
        K::BooleanLiteral(t) => {
            value["value"] = json!(t.value(c.ast));
            "BooleanLiteral"
        }
        K::BigIntLiteral(t) => {
            value["value"] = json!(c.ast.get_utf8(t.raw(c.ast)));
            "BigIntLiteral"
        }
        K::TsArrayType(t) => {
            value["elementType"] = raw(c, t.element_type(c.ast).node_id())?;
            "TSArrayType"
        }
        K::TsTypeReference(t) => {
            value["typeName"] = raw(c, t.type_name(c.ast).node_id())?;
            if let Some(a) = t.type_arguments(c.ast) {
                value["typeParameters"] = raw(c, a.node_id())?;
            }
            "TSTypeReference"
        }
        K::TsTypeParameterInstantiation(t) => {
            value["params"] = raw_types(c, t.params(c.ast))?;
            "TSTypeParameterInstantiation"
        }
        K::TsQualifiedName(t) => {
            value["left"] = raw(c, t.left(c.ast).node_id())?;
            value["right"] = raw(c, t.right(c.ast).node_id())?;
            "TSQualifiedName"
        }
        K::TsUnionType(t) => {
            value["types"] = raw_types(c, t.types(c.ast))?;
            "TSUnionType"
        }
        K::TsIntersectionType(t) => {
            value["types"] = raw_types(c, t.types(c.ast))?;
            "TSIntersectionType"
        }
        K::ThisExpression(_) => "ThisExpression",
        K::UnaryExpression(_) => "UnaryExpression",
        K::TemplateLiteral(_) => "TemplateLiteral",
        K::TsInterfaceBody(_) => "TSInterfaceBody",
        K::TsTypeParameterDeclaration(_) => "TSTypeParameterDeclaration",
        K::TsAnyKeyword(_) => "TSAnyKeyword",
        K::TsUnknownKeyword(_) => "TSUnknownKeyword",
        K::TsNeverKeyword(_) => "TSNeverKeyword",
        K::TsVoidKeyword(_) => "TSVoidKeyword",
        K::TsNullKeyword(_) => "TSNullKeyword",
        K::TsUndefinedKeyword(_) => "TSUndefinedKeyword",
        K::TsStringKeyword(_) => "TSStringKeyword",
        K::TsNumberKeyword(_) => "TSNumberKeyword",
        K::TsBigIntKeyword(_) => "TSBigIntKeyword",
        K::TsBooleanKeyword(_) => "TSBooleanKeyword",
        K::TsSymbolKeyword(_) => "TSSymbolKeyword",
        K::TsObjectKeyword(_) => "TSObjectKeyword",
        K::TsIntrinsicKeyword(_) => "TSIntrinsicKeyword",
        K::TsThisType(_) => "TSThisType",
        K::TsImportType(_) => "TSImportType",
        K::TsTemplateLiteralType(_) => "TSTemplateLiteralType",
        K::TsTupleType(_) => "TSTupleType",
        K::TsOptionalType(_) => "TSOptionalType",
        K::TsRestType(_) => "TSRestType",
        K::TsJsDocNullableType(_) => "TSJSDocNullableType",
        K::TsJsDocNonNullableType(_) => "TSJSDocNonNullableType",
        K::TsJsDocUnknownType(_) => "TSJSDocUnknownType",
        K::TsConditionalType(_) => "TSConditionalType",
        K::TsInferType(_) => "TSInferType",
        K::TsFunctionType(_) => "TSFunctionType",
        K::TsConstructorType(_) => "TSConstructorType",
        K::TsTypePredicate(_) => "TSTypePredicate",
        K::TsTypeLiteral(_) => "TSTypeLiteral",
        K::TsMappedType(_) => "TSMappedType",
        _ => return Err("unsupported raw type metadata"),
    };
    value["type"] = json!(tag);
    Ok(value)
}

fn raw_types(c: &Context, types: n::SubRange<n::TsType>) -> Result<Value> {
    types
        .iter()
        .map(|i| raw(c, c.ast.get_node_in_sub_range(i).node_id()))
        .collect::<Result<Vec<_>>>()
        .map(Value::Array)
}

fn raw_id(v: &b::RawNode, c: &Context) -> Result<n::NodeId> {
    v.parse_value()["_nodeId"]
        .as_u64()
        .filter(|&id| id < c.input_nodes as u64)
        .map(|id| n::NodeId::from_raw(id as u32))
        .ok_or("missing original type node")
}
impl Codec<b::RawNode> for n::TsType {
    fn read(self, c: &Context) -> Result<b::RawNode> {
        Ok(b::RawNode::from_value(&raw(c, self.node_id())?))
    }
    fn write(v: &b::RawNode, c: &mut Context) -> Result<Self> {
        Self::checked(raw_id(v, c)?, c)
    }
}
macro_rules! raw_type {
    ($($ty:ident),*) => {$(
        impl Codec<b::RawNode> for n::$ty {
            fn read(self,c:&Context)->Result<b::RawNode> {
                Ok(b::RawNode::from_value(&raw(c,self.node_id())?))
            }
            fn write(v:&b::RawNode,c:&mut Context)->Result<Self> {
                match c.ast.kind_data(raw_id(v,c)?) {
                    n::NodeKindData::$ty(node) => Ok(node),
                    _ => Err("unexpected type metadata"),
                }
            }
        }
    )*};
}
raw_type!(
    TsTypeAnnotation,
    TsTypeParameterInstantiation,
    TsTypeParameterDeclaration
);
macro_rules! preserved {
    ($next:ident => $babel:ident |$node:ident,$c:ident| {$($field:ident : $value:expr),*}) => {
        impl Codec<b::$babel> for n::$next {
            fn read(self,$c:&Context)->Result<b::$babel> {
                let $node=self;
                Ok(b::$babel{base:$c.base(self),$($field:$value,)*})
            }
            fn write(v:&b::$babel,c:&mut Context)->Result<Self> {
                match c.original(&v.base) {
                    Some(n::NodeKindData::$next(node)) => Ok(node),
                    _ => Err("missing original declaration"),
                }
            }
        }
    };
}
preserved!(TsTypeAliasDeclaration => TSTypeAliasDeclaration |d, c| {
    id: d.id(c.ast).read(c)?,
    type_parameters: d.type_parameters(c.ast).read(c)?,
    type_annotation: d.type_annotation(c.ast).read(c)?,
    declare: Some(d.declare(c.ast))
});
preserved!(TsInterfaceDeclaration => TSInterfaceDeclaration |d, c| {
    id: d.id(c.ast).read(c)?,
    type_parameters: d.type_parameters(c.ast).read(c)?,
    body: b::RawNode::from_value(&raw(c,d.body(c.ast).node_id())?),
    extends: None,
    declare: Some(d.declare(c.ast))
});
preserved!(TsEnumDeclaration => TSEnumDeclaration |d, c| {
    id: d.id(c.ast).read(c)?,
    members: vec![],
    is_const: Some(d.is_const(c.ast)),
    declare: Some(d.declare(c.ast))
});
preserved!(TsModuleDeclaration => TSModuleDeclaration |d, c| {
    id: b::RawNode::from_value(&raw(c,d.id(c.ast).node_id())?),
    body: b::RawNode::null(),
    declare: Some(d.declare(c.ast)),
    global: None
});
preserved!(TsFunction => TSDeclareFunction |d, c| {
    id: d.id(c.ast).read(c)?,
    params: vec![],
    generator: Some(d.generator(c.ast)),
    is_async: Some(d.r#async(c.ast)),
    type_parameters: d.type_parameters(c.ast).read(c)?,
    return_type: d.return_type(c.ast).read(c)?,
    declare: Some(d.declare(c.ast))
});
macro_rules! class {
    ($b:ident $(,$f:ident=$e:expr)*) => {
        preserved!(Class => $b |d, c| {
            id: d.id(c.ast).read(c)?, super_class: d.super_class(c.ast).read(c)?,
            body: b::ClassBody { base: c.base(d.body(c.ast)), body: vec![] },
            decorators: None, implements: None, type_parameters: d.type_parameters(c.ast).read(c)?,
            super_type_parameters: d.super_type_arguments(c.ast).read(c)? $(,$f:$e)*
        });
    };
}
class!(ClassExpression);
class!(
    ClassDeclaration,
    is_abstract = None,
    declare = None,
    mixins = None
);
