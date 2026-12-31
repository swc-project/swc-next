//! TypeScript design metadata. Only decorated members turn type annotations
//! into value reads. Those reads share the driver's semantic index.

use rustc_hash::FxHashMap;
use swc_next_ecma_ast::{
    Argument, Ast, AstUtf8, Class, DUMMY_SP, Expr, FormalParameterItemData, MethodDefinition,
    MethodDefinitionKind, SymbolId, TsLiteralData, TsQualifiedNameLeftData, TsType,
    TsTypeAnnotation, TsTypeData, TsTypeName, TsTypeNameData,
};
use swc_next_ecma_semantic::SymbolFlags;

use super::array;
use crate::context::{HelperKind, TransformCtx};

pub(super) struct Metadata<'s> {
    class: Option<SymbolId>,
    enums: Option<&'s FxHashMap<SymbolId, &'static str>>,
}

impl<'s> Metadata<'s> {
    pub fn new(
        class: Class,
        enums: Option<&'s FxHashMap<SymbolId, &'static str>>,
        ctx: &TransformCtx<'_, '_>,
    ) -> Self {
        Self {
            class: class
                .id(ctx.ast)
                .and_then(|id| ctx.semantic().symbol_of(id.node_id())),
            enums,
        }
    }

    pub fn property(
        &self,
        ann: TsTypeAnnotation,
        list: &mut Vec<Expr>,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        let value = self.emit(Some(ann), ctx);
        append(list, "design:type", value, ctx);
    }

    pub fn method(
        &self,
        method: MethodDefinition,
        list: &mut Vec<Expr>,
        ctx: &mut TransformCtx<'_, '_>,
    ) {
        let function = method.value(ctx.ast);
        let params = function.params(ctx.ast);
        let mut args = Vec::with_capacity(params.items(ctx.ast).len() + 1);
        for slot in params.items(ctx.ast).iter() {
            let item = ctx.ast.get_node_in_sub_range(slot);
            let parameter = match ctx.ast.formal_parameter_item_data(item) {
                FormalParameterItemData::FormalParameter(param) => param,
                FormalParameterItemData::TsParameterProperty(prop) => prop.parameter(ctx.ast),
            };
            args.push(parameter.type_annotation(ctx.ast));
        }
        if let Some(rest) = params.rest(ctx.ast) {
            args.push(rest.type_annotation(ctx.ast));
        }

        let kind = method.kind(ctx.ast);
        let value = match kind {
            MethodDefinitionKind::Constructor | MethodDefinitionKind::Method => {
                ctx.intrinsic("Function")
            }
            MethodDefinitionKind::Get => self.emit(function.return_type(ctx.ast), ctx),
            MethodDefinitionKind::Set => self.emit(args.first().copied().flatten(), ctx),
        };
        append(list, "design:type", value, ctx);

        let args = args.into_iter().map(|ty| self.emit(ty, ctx)).collect();
        let params = array(args, ctx);
        append(list, "design:paramtypes", params, ctx);

        if kind == MethodDefinitionKind::Method {
            let result = if function.r#async(ctx.ast) {
                ctx.intrinsic("Promise")
            } else {
                self.emit(function.return_type(ctx.ast), ctx)
            };
            append(list, "design:returntype", result, ctx);
        }
    }

    fn emit(&self, annotation: Option<TsTypeAnnotation>, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        let Some(annotation) = annotation else {
            return ctx.undefined();
        };
        match classify(annotation.type_annotation(ctx.ast), ctx.ast) {
            Type::Void | Type::Never => ctx.undefined(),
            Type::Global("BigInt") => {
                let name = ctx.ast.add_utf8("BigInt");
                reference(name, Vec::new(), ctx)
            }
            Type::Global(name) => ctx.intrinsic(name),
            Type::Reference(name) => self.reference(name, ctx),
        }
    }

    fn reference(&self, name: TsTypeName, ctx: &mut TransformCtx<'_, '_>) -> Expr {
        let mut path = Vec::new();
        let root = match ctx.ast.ts_type_name_data(name) {
            TsTypeNameData::IdentifierReference(id) => id,
            TsTypeNameData::TsQualifiedName(mut current) => loop {
                path.push(current.right(ctx.ast).name(ctx.ast));
                match ctx.ast.ts_qualified_name_left_data(current.left(ctx.ast)) {
                    TsQualifiedNameLeftData::IdentifierReference(id) => break id,
                    TsQualifiedNameLeftData::TsQualifiedName(inner) => current = inner,
                    _ => return ctx.intrinsic("Object"),
                }
            },
        };
        if let Some(symbol) = ctx.reference_symbol(root.node_id()) {
            let flags = ctx.semantic().symbol_flags(symbol);
            if Some(symbol) == self.class
                || !flags.in_value_space() && !flags.contains(SymbolFlags::IMPORT)
            {
                return ctx.intrinsic("Object");
            }
            if let Some(kind) = self.enums.and_then(|enums| enums.get(&symbol)) {
                return ctx.intrinsic(kind);
            }
        }
        path.reverse();
        reference(root.name(ctx.ast), path, ctx)
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Type {
    Void,
    Never,
    Global(&'static str),
    Reference(TsTypeName),
}

fn classify(ty: TsType, ast: &Ast<'_>) -> Type {
    use Type::Global;
    match ast.ts_type_data(ty) {
        TsTypeData::TsNeverKeyword(_) => Type::Never,
        TsTypeData::TsVoidKeyword(_)
        | TsTypeData::TsNullKeyword(_)
        | TsTypeData::TsUndefinedKeyword(_) => Type::Void,
        TsTypeData::TsStringKeyword(_) | TsTypeData::TsTemplateLiteralType(_) => Global("String"),
        TsTypeData::TsBooleanKeyword(_) | TsTypeData::TsTypePredicate(_) => Global("Boolean"),
        TsTypeData::TsNumberKeyword(_) => Global("Number"),
        TsTypeData::TsBigIntKeyword(_) => Global("BigInt"),
        TsTypeData::TsSymbolKeyword(_) => Global("Symbol"),
        TsTypeData::TsFunctionType(_) | TsTypeData::TsConstructorType(_) => Global("Function"),
        TsTypeData::TsArrayType(_) | TsTypeData::TsTupleType(_) => Global("Array"),
        TsTypeData::TsTypeReference(reference) => Type::Reference(reference.type_name(ast)),
        TsTypeData::TsParenthesizedType(node) => classify(node.type_annotation(ast), ast),
        TsTypeData::TsLiteralType(literal) => match ast.ts_literal_data(literal.literal(ast)) {
            TsLiteralData::StringLiteral(_) | TsLiteralData::TemplateLiteral(_) => Global("String"),
            TsLiteralData::BooleanLiteral(_) => Global("Boolean"),
            TsLiteralData::NumericLiteral(_) => Global("Number"),
            TsLiteralData::BigIntLiteral(_) => Global("BigInt"),
            TsLiteralData::UnaryExpression(node) if node.argument(ast).is_big_int_literal(ast) => {
                Global("BigInt")
            }
            TsLiteralData::UnaryExpression(_) => Global("Number"),
        },
        TsTypeData::TsUnionType(node) => common(
            node.types(ast)
                .iter()
                .map(|slot| ast.get_node_in_sub_range(slot)),
            ast,
        ),
        TsTypeData::TsIntersectionType(node) => common(
            node.types(ast)
                .iter()
                .map(|slot| ast.get_node_in_sub_range(slot)),
            ast,
        ),
        TsTypeData::TsConditionalType(node) => {
            common([node.true_type(ast), node.false_type(ast)], ast)
        }
        _ => Global("Object"),
    }
}

fn common(types: impl IntoIterator<Item = TsType>, ast: &Ast<'_>) -> Type {
    let mut result = Type::Never;
    for ty in types {
        let item = classify(ty, ast);
        if item == Type::Never {
            continue;
        }
        if result != Type::Never && result != item {
            return Type::Global("Object");
        }
        result = item;
    }
    result
}

fn reference(name: AstUtf8, path: Vec<AstUtf8>, ctx: &mut TransformCtx<'_, '_>) -> Expr {
    let callee = ctx.helper_reference(HelperKind::MetadataType, ctx.current_scope());
    let read = ctx.arrow([], |ctx, []| ctx.read_name(name, DUMMY_SP));
    if path.is_empty() {
        return ctx.call(callee, [Argument::Expr(read)]);
    }
    let keys = path
        .into_iter()
        .map(|key| {
            ctx.add_node(|ast| ast.expr_string_literal(DUMMY_SP, key.into(), ast.empty_utf8()))
        })
        .collect();
    let keys = array(keys, ctx);
    ctx.call(callee, [read, keys].map(Argument::Expr))
}

fn append(list: &mut Vec<Expr>, key: &str, value: Expr, ctx: &mut TransformCtx<'_, '_>) {
    let helper = ctx.helper_reference(HelperKind::DecorateMetadata, ctx.current_scope());
    let key = ctx.add_node(|ast| {
        let name = ast.add_utf8(key);
        ast.expr_string_literal(DUMMY_SP, name.into(), ast.empty_utf8())
    });
    list.push(ctx.call(helper, [key, value].map(Argument::Expr)));
}
