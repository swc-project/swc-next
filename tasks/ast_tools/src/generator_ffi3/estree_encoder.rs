use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
};

use convert_case::{Case, Casing};

use crate::{
    output::RawOutput,
    schema::{AstStruct, AstType, FieldLocation, Schema, TypeId},
};

use crate::generator::estree::ENUMS;

const OUTPUT_DIR: &str = "npm/core-ffi3/src-js/protocol";

// Switch hit frequencies from the 25 codec benchmark fixtures, normalized per
// fixture and combined across JS/TS. Unobserved cases follow the profiled cases.
const ESTREE_TYPE_ORDER: &[&str] = &[
    "Identifier",
    "MemberExpression",
    "Literal",
    "CallExpression",
    "VariableDeclaration",
    "ExpressionStatement",
    "TSTypeReference",
    "BinaryExpression",
    "Property",
    "AssignmentExpression",
    "BlockStatement",
    "JSXIdentifier",
    "IfStatement",
    "LogicalExpression",
    "ReturnStatement",
    "ThisExpression",
    "ObjectExpression",
    "FunctionDeclaration",
    "JSXAttribute",
    "UnaryExpression",
    "JSXText",
    "ParenthesizedExpression",
    "FunctionExpression",
    "ImportSpecifier",
    "ConditionalExpression",
    "JSXElement",
    "JSXExpressionContainer",
    "ArrowFunctionExpression",
    "ImportDeclaration",
    "ArrayExpression",
    "TemplateLiteral",
    "ObjectPattern",
    "TSAsExpression",
    "ChainExpression",
    "NewExpression",
    "ImportDefaultSpecifier",
    "UpdateExpression",
    "TSStringKeyword",
    "TSPropertySignature",
    "MethodDefinition",
    "AwaitExpression",
    "TSUnionType",
    "PrivateIdentifier",
    "ExportNamedDeclaration",
    "TSAnyKeyword",
    "TSIntersectionType",
    "TSTupleType",
    "TSLiteralType",
    "SpreadElement",
    "ForStatement",
    "TSIndexedAccessType",
    "TSVoidKeyword",
    "BreakStatement",
    "TSNonNullExpression",
    "TSTypeLiteral",
    "TSTypeAliasDeclaration",
    "TSUndefinedKeyword",
    "ThrowStatement",
    "TSBooleanKeyword",
    "SequenceExpression",
    "TSNumberKeyword",
    "PropertyDefinition",
    "WhileStatement",
    "TSArrayType",
    "TSTypeQuery",
    "TSFunctionType",
    "TSInterfaceDeclaration",
    "TSNullKeyword",
    "TSMethodSignature",
    "TSConditionalType",
    "TSQualifiedName",
    "TSImportType",
    "ForOfStatement",
    "TaggedTemplateExpression",
    "SwitchStatement",
    "TryStatement",
    "ArrayPattern",
    "ClassDeclaration",
    "JSXMemberExpression",
    "ForInStatement",
    "AssignmentPattern",
    "TSCallSignatureDeclaration",
    "TSNeverKeyword",
    "ExportDefaultDeclaration",
    "TSUnknownKeyword",
    "ContinueStatement",
    "JSXFragment",
    "TSEnumDeclaration",
    "TSIndexSignature",
    "TSInferType",
    "TSTypeOperator",
    "JSXSpreadAttribute",
    "TSTemplateLiteralType",
    "ImportNamespaceSpecifier",
    "TSParenthesizedType",
    "ImportExpression",
    "TSInstantiationExpression",
    "TSMappedType",
    "Super",
    "DoWhileStatement",
    "TSModuleDeclaration",
    "EmptyStatement",
    "JSXEmptyExpression",
    "TSNamedTupleMember",
    "LabeledStatement",
    "TSDeclareFunction",
    "TSTypePredicate",
    "TSAbstractMethodDefinition",
    "YieldExpression",
    "TSRestType",
    "TSObjectKeyword",
    "MetaProperty",
    "TSAbstractPropertyDefinition",
    "TSSymbolKeyword",
    "TSConstructorType",
    "TSSatisfiesExpression",
    "ClassExpression",
    "TSModuleBlock",
    "DebuggerStatement",
    "WithStatement",
    "ExportAllDeclaration",
    "RestElement",
    "AccessorProperty",
    "StaticBlock",
    "JSXNamespacedName",
    "JSXSpreadChild",
    "TSExportAssignment",
    "TSNamespaceExportDeclaration",
    "TSImportEqualsDeclaration",
    "TSTypeAssertion",
    "TSParameterProperty",
    "TSAbstractAccessorProperty",
    "TSBigIntKeyword",
    "TSIntrinsicKeyword",
    "TSThisType",
    "TSOptionalType",
    "TSJSDocNullableType",
    "TSJSDocNonNullableType",
    "TSJSDocUnknownType",
    "TSConstructSignatureDeclaration",
    "TSExternalModuleReference",
];

pub fn estree_encoder(schema: &Schema) -> Vec<RawOutput> {
    let mut outputs = Vec::new();
    for (is_ts, suffix, name) in [(false, "js", "encodeJs"), (true, "ts", "encodeTs")] {
        outputs.push(RawOutput {
            path: format!("{OUTPUT_DIR}/encode-{suffix}.js"),
            content: encoder_source(schema, is_ts, name).into_bytes(),
        });
    }
    outputs
}

fn encoder_source(schema: &Schema, is_ts: bool, name: &str) -> String {
    let encoder_enums: Vec<_> = ENUMS
        .iter()
        .copied()
        .chain([(
            "NumericLiteralKind",
            &["\"decimal\"", "\"hex\"", "\"octal\"", "\"binary\""][..],
        )])
        .collect();
    let mut enums = String::from("const ENUMS = Object.freeze([\n");
    for (name, values) in &encoder_enums {
        writeln!(enums, "  [{}], // {name}", values.join(", ")).unwrap();
    }
    enums.push_str("]);\n");
    let mut output = PREAMBLE.replace("__ENUMS__", &enums);
    let mut helpers = String::from(HELPERS);
    let dispatch = EncoderDispatch::new(schema, is_ts);
    for (kind, ast) in schema
        .types
        .iter()
        .filter_map(|ty| match ty {
            AstType::Struct(ast) => Some(ast),
            _ => None,
        })
        .enumerate()
    {
        if !is_ts && ast.name.starts_with("Ts") {
            continue;
        }
        write_struct_encoder(&mut helpers, kind, ast, schema, &dispatch);
    }
    write_enum_encoders(&mut helpers, &dispatch);
    write_lazy_patch_helpers(&mut helpers, schema, is_ts, &dispatch);
    for line in helpers.lines() {
        writeln!(output, "{}", line.strip_prefix("  ").unwrap_or(line)).unwrap();
    }
    output.push_str(&ENCODE_START.replace("encode(program)", &format!("{name}(program)")));
    output.push_str(&POSTAMBLE.replace(
        "export { encode };",
        &format!("export {{ {name}, _encodeLazyDelta as {name}Delta }};"),
    ));
    // Assign indices from the same table used to emit the enum arrays.
    for (index, (name, _)) in encoder_enums.iter().enumerate() {
        output = output.replace(
            &format!("enumValue(\"{name}\","),
            &format!("enumValue({index},"),
        );
    }
    output
}

fn write_struct_encoder(
    output: &mut String,
    kind: usize,
    ast: &AstStruct,
    schema: &Schema,
    dispatch: &EncoderDispatch,
) {
    let name = &ast.name;
    let parameters = match name.as_str() {
        "FormalParameters" => "n, from = 0, kind = \"formal\"",
        "Function" | "TsFunction" => "n, parameterKind = \"formal\"",
        "TemplateElement" => "n, delimited",
        _ => "n",
    };
    writeln!(output, "  function enc{name}({parameters}) {{").unwrap();
    if name == "FormalParameter" || name == "TsIndexSignatureParameter" {
        writeln!(
            output,
            "    if (activeLazyAst !== null && n !== null && typeof n === \"object\") {{\n      const _ls = n[LAZY_NODE];\n      if (_ls !== undefined && _ls._ast === activeLazyAst) {{\n        if (_ls._kind === {kind} && _ls._id !== patchSelfId) return _ls._id;\n        if (_ls._owner !== null && _ls._owner._kind === {kind} && _ls._owner._id !== patchSelfId) return _ls._owner._id;\n      }}\n    }}"
        )
        .unwrap();
    } else if name != "FormalParameters" {
        writeln!(
            output,
            "    if (activeLazyAst !== null && n !== null && typeof n === \"object\") {{\n      const _ls = n[LAZY_NODE];\n      if (_ls !== undefined && _ls._ast === activeLazyAst && _ls._kind === {kind} && _ls._id !== patchSelfId) return _ls._id;\n    }}"
        )
        .unwrap();
    }
    if name.starts_with("Ts") {
        output.push_str("    isTs = 1;\n");
    }
    write_special_prelude(output, name, dispatch.is_ts);

    let layout = &ast.layout;
    let mut fields = Vec::with_capacity(ast.fields.len());
    let mut ts_flags = Vec::new();

    for (field_index, field) in ast.fields.iter().enumerate() {
        let ty = &schema.types[field.type_id];
        let ts_field = is_ts_field(name, &field.name, ty, schema);
        let source = field_source(name, &field.name);
        let source = if !dispatch.is_ts && name == "PropertyDefinition" && field.name == "accessor"
        {
            "n.type === \"AccessorProperty\"".into()
        } else if field.attrs.estree_skip {
            "0".into()
        } else {
            source
        };
        let value = if !dispatch.is_ts && ts_field {
            match ty {
                AstType::Option(_) => "NULL".into(),
                AstType::SubRange(_) => "0".into(),
                _ => "0".into(),
            }
        } else {
            encode_expression(name, &field.name, ty, schema, dispatch, &source)
        };
        let local = format!("v_{field_index}");
        writeln!(output, "    const {local} = {value};").unwrap();

        if dispatch.is_ts && !name.starts_with("Ts") {
            // TS child encoders set the flag themselves; shared scalar fields do not.
            if ts_field && matches!(ty, AstType::Primitive(_)) {
                ts_flags.push(local.clone());
            } else if field.name == "decorators"
                && matches!(name.as_str(), "FormalParameter" | "FormalParameterRest")
            {
                ts_flags.push(format!("({source}?.length ?? 0)"));
            }
        }

        let source = if !dispatch.is_ts && ts_field {
            "null".into()
        } else {
            source
        };
        fields.push((
            ty,
            local,
            source,
            range_length(name, &field.name),
            layout.fields[field_index],
        ));
    }

    if !ts_flags.is_empty() {
        writeln!(output, "    isTs |= {};", ts_flags.join(" | ")).unwrap();
    }

    let value = |name| {
        let index = ast
            .fields
            .iter()
            .position(|field| field.name == name)
            .unwrap();
        &fields[index].1
    };
    if name == "FormalParameter" && dispatch.is_ts {
        writeln!(
            output,
            "    if ({optional} && {annotation} === NULL && {initializer} !== NULL && {pattern} >= nodeBase) {{\n      const span = ({pattern} - nodeBase) * 2;\n      // Undo the decoder's optional-marker extension without underflowing empty spans.\n      spans[span + 1] -= spans[span + 1] > spans[span];\n    }}",
            optional = value("optional"),
            annotation = value("type_annotation"),
            initializer = value("initializer"),
            pattern = value("pattern"),
        )
        .unwrap();
    }

    if layout.extra_count != 0 {
        writeln!(
            output,
            "    const extraId = allocExtra({});",
            layout.extra_count
        )
        .unwrap();
    }
    let (start, end) = span_expression(name);
    writeln!(
        output,
        "    const index = allocNode({kind}, {start}, {end});"
    )
    .unwrap();
    if name == "TemplateElement" {
        writeln!(
            output,
            "    if (delimited) {{\n      const span = (index - nodeBase) * 2;\n      const endOffset = 2 - {tail};\n      // TS ESTree spans include delimiters; wire spans cover only raw content.\n      const trim = spans[span + 1] - spans[span] > endOffset;\n      spans[span] += trim;\n      spans[span + 1] -= endOffset * trim;\n    }}",
            tail = value("tail"),
        )
        .unwrap();
    }
    if let Some(offset) = layout.extra_start_offset() {
        writeln!(output, "    setPayloadU32(index, {offset}, extraId);").unwrap();
    }
    for (ty, local, source, length, location) in fields {
        write_value(output, ty, schema, &local, &source, length, location);
    }
    output.push_str("    return index;\n  }\n\n");
}

fn write_value(
    output: &mut String,
    ty: &AstType,
    schema: &Schema,
    value: &str,
    source: &str,
    length: Option<&str>,
    location: FieldLocation,
) {
    let setter = |kind: &str, byte_offset: usize, component: &str| match location {
        FieldLocation::Payload { offset, .. } => {
            format!(
                "setPayload{kind}(index, {}, {component});",
                offset + byte_offset
            )
        }
        FieldLocation::Extra { index } => {
            format!("setExtra{kind}(extraId + {index}, {byte_offset}, {component});")
        }
        FieldLocation::Flags { shift, mask } => {
            if shift == 0 {
                format!("nodeFlags[index - nodeBase] |= ({component}) & {mask};")
            } else {
                format!("nodeFlags[index - nodeBase] |= (({component}) & {mask}) << {shift};")
            }
        }
    };

    if let Some((string, optional)) = string_type(ty, schema) {
        let encoder = "encStr";
        let wtf8 = if string == "AstWtf8" { ", true" } else { "" };
        let destination = buffer_destination(location);
        if optional {
            writeln!(output, "    if ({value} == null) {{").unwrap();
            writeln!(output, "      {}", setter("U32", 0, "NULL")).unwrap();
            writeln!(output, "      {}", setter("U32", 4, "0")).unwrap();
            writeln!(output, "    }} else {{").unwrap();
            writeln!(output, "      {encoder}({value}, {destination}{wtf8});").unwrap();
            output.push_str("    }\n");
        } else {
            writeln!(output, "    {encoder}({value}, {destination}{wtf8});").unwrap();
        }
        return;
    }

    match ty {
        AstType::Struct(_) | AstType::Enum(_) => {
            writeln!(output, "    {}", setter("U32", 0, value)).unwrap();
        }
        AstType::SubRange(_) => {
            let destination = buffer_destination(location);
            if let Some(length) = length {
                writeln!(output, "    writeRange({value}, {length}, {destination});").unwrap();
            } else {
                writeln!(
                    output,
                    "    writeArrayRange({value}, {source}, {destination});"
                )
                .unwrap();
            }
        }

        AstType::Option(option) => match &schema.types[option.inner_type_id] {
            AstType::Struct(_) | AstType::Enum(_) => {
                writeln!(output, "    {}", setter("U32", 0, value)).unwrap();
            }
            AstType::Primitive(primitive) if primitive.name == "Span" => {
                writeln!(output, "    {}", setter("U32", 0, &format!("{value}[0]"))).unwrap();
                writeln!(output, "    {}", setter("U32", 4, &format!("{value}[1]"))).unwrap();
            }
            AstType::Primitive(primitive) => {
                let kind = primitive_setter(primitive.name, schema);
                writeln!(output, "    {}", setter(kind, 0, value)).unwrap();
            }
            inner => panic!("unsupported optional encoder type: {}", inner.name()),
        },
        AstType::Primitive(primitive) => match primitive.name {
            "Span" => {
                writeln!(output, "    {}", setter("U32", 0, &format!("{value}[0]"))).unwrap();
                writeln!(output, "    {}", setter("U32", 4, &format!("{value}[1]"))).unwrap();
            }
            name => {
                let kind = primitive_setter(name, schema);
                writeln!(output, "    {}", setter(kind, 0, value)).unwrap();
            }
        },
    }
}

fn range_length(node: &str, field: &str) -> Option<&'static str> {
    match (node, field) {
        ("Program" | "FunctionBody" | "TsModuleBlock", "directives") => Some("_directiveCount"),
        ("Program" | "FunctionBody" | "TsModuleBlock", "body") => Some("_length - _directiveCount"),
        ("FormalParameters", "items")
        | ("ArrayPattern", "elements")
        | ("ObjectPattern", "properties") => Some("_itemCount"),
        _ => None,
    }
}

fn buffer_destination(location: FieldLocation) -> String {
    match location {
        FieldLocation::Payload { offset, .. } => {
            format!("payload, (index - nodeBase) * 8 + {offset}")
        }
        FieldLocation::Extra { index } => format!("extra, (extraId - extraBase + {index}) * 4"),
        FieldLocation::Flags { .. } => unreachable!("string field cannot live in flags"),
    }
}

fn string_type<'a>(ty: &'a AstType, schema: &'a Schema) -> Option<(&'a str, bool)> {
    let (inner, optional) = match ty {
        AstType::Option(option) => (&schema.types[option.inner_type_id], true),
        ty => (ty, false),
    };
    match inner {
        AstType::Primitive(primitive) if matches!(primitive.name, "AstUtf8" | "AstWtf8") => {
            Some((primitive.name, optional))
        }
        _ => None,
    }
}

fn primitive_setter<'a>(name: &str, schema: &'a Schema) -> &'a str {
    match name {
        "bool" | "u8" => "U8",
        "i8" => "I8",
        "u16" => "U16",
        "i16" => "I16",
        "u32" | "ScopeId" | "SymbolId" => "U32",
        "i32" => "I32",
        "f64" => "F64",
        name if schema.repr_sizes.contains_key(name)
            || matches!(
                name,
                "SourceType"
                    | "ImportPhase"
                    | "MethodDefinitionKind"
                    | "Accessibility"
                    | "ClassType"
                    | "BinaryOperator"
                    | "LogicalOperator"
                    | "UnaryOperator"
                    | "UpdateOperator"
                    | "AssignmentOperator"
                    | "VariableKind"
                    | "FunctionType"
                    | "FormalParameterKind"
                    | "PropertyKind"
                    | "NumericLiteralKind"
                    | "ImportOrExportKind"
                    | "TsTypeOperatorKind"
                    | "TsMethodSignatureKind"
                    | "TsModuleDeclarationKind"
                    | "TsMappedTypeModifier"
            ) =>
        {
            "U8"
        }
        _ => panic!("unsupported primitive encoder type: {name}"),
    }
}

fn encode_expression(
    node: &str,
    field: &str,
    ty: &AstType,
    schema: &Schema,
    dispatch: &EncoderDispatch,
    source: &str,
) -> String {
    match ty {
        AstType::Struct(ast) if ast.name == "FormalParameters" => {
            let from = if dispatch.is_ts && has_this_param(node) {
                "_paramStart"
            } else {
                "0"
            };
            let kind = match node {
                "Function" | "TsFunction" => "parameterKind",
                "ArrowFunctionExpression" => "\"arrow\"",
                "TsFunctionType"
                | "TsConstructorType"
                | "TsMethodSignature"
                | "TsCallSignatureDeclaration"
                | "TsConstructSignatureDeclaration" => "\"signature\"",
                _ => unreachable!("unsupported formal parameter owner: {node}"),
            };
            format!("encFormalParameters({source}, {from}, {kind})")
        }
        AstType::Struct(ast) => child_expression(node, field, &format!("enc{}", ast.name), source),
        AstType::Enum(ast) => {
            child_expression(node, field, &dispatch.encoder_name(&ast.name), source)
        }
        AstType::SubRange(range) => {
            let inner = &schema.types[range.inner_type_id];
            let (inner, holes) = match inner {
                AstType::Option(option) => (&schema.types[option.inner_type_id], true),
                inner => (inner, false),
            };
            let encoder = encoder_name(inner, dispatch);
            match (node, field) {
                ("TemplateLiteral" | "TsTemplateLiteralType", "quasis") => {
                    format!("encTemplateElements({source}, n.start)")
                }
                ("Program" | "FunctionBody" | "TsModuleBlock", "directives") => {
                    format!("encArraySlice(_body, {encoder}, 0, _directiveCount)")
                }
                ("Program" | "FunctionBody" | "TsModuleBlock", "body") => {
                    format!("encArraySlice(_body, {encoder}, _directiveCount, _length)")
                }
                ("FormalParameters", "items")
                | ("ArrayPattern", "elements")
                | ("ObjectPattern", "properties") => "_itemsStart".into(),
                _ => format!("encArray({source}, {encoder}, {holes})"),
            }
        }
        AstType::Option(option) => match &schema.types[option.inner_type_id] {
            AstType::Struct(ast) => format!(
                "{source} == null ? NULL : {}",
                child_expression(node, field, &format!("enc{}", ast.name), source)
            ),
            AstType::Enum(ast) => format!(
                "{source} == null ? NULL : {}",
                child_expression(node, field, &dispatch.encoder_name(&ast.name), source,)
            ),
            AstType::Primitive(primitive) if primitive.name == "ImportPhase" => {
                format!("{source} == null ? 0xff : enumValue(\"ImportPhase\", {source})")
            }
            AstType::Primitive(primitive) if matches!(primitive.name, "ScopeId" | "SymbolId") => {
                "0".into()
            }
            AstType::Primitive(primitive) if matches!(primitive.name, "AstUtf8" | "AstWtf8") => {
                source.into()
            }
            AstType::Primitive(primitive) if primitive.name == "Span" => {
                format!("{source} == null ? [0, 0] : [{source}.start, {source}.end]")
            }
            inner => panic!("unsupported optional encoder type: {}", inner.name()),
        },
        AstType::Primitive(primitive) => match primitive.name {
            "AstUtf8" | "AstWtf8" => source.into(),
            "bool" => format!("{source} ? 1 : 0"),
            "Span" => format!("[{source}.start, {source}.end]"),
            "ScopeId" | "SymbolId" => "0".into(),
            name if schema.repr_sizes.contains_key(name)
                || matches!(
                    name,
                    "SourceType"
                        | "ImportPhase"
                        | "MethodDefinitionKind"
                        | "Accessibility"
                        | "ClassType"
                        | "BinaryOperator"
                        | "LogicalOperator"
                        | "UnaryOperator"
                        | "UpdateOperator"
                        | "AssignmentOperator"
                        | "VariableKind"
                        | "FunctionType"
                        | "FormalParameterKind"
                        | "PropertyKind"
                        | "NumericLiteralKind"
                        | "ImportOrExportKind"
                        | "TsTypeOperatorKind"
                        | "TsMethodSignatureKind"
                        | "TsModuleDeclarationKind"
                        | "TsMappedTypeModifier"
                ) =>
            {
                format!("enumValue(\"{name}\", {source})")
            }
            _ => format!("{source} ?? 0"),
        },
    }
}

fn encoder_name(ty: &AstType, dispatch: &EncoderDispatch) -> String {
    match ty {
        AstType::Struct(ast) => format!("enc{}", ast.name),
        AstType::Enum(ast) => dispatch.encoder_name(&ast.name),
        _ => panic!("array items must be AST nodes"),
    }
}

fn child_expression(node: &str, field: &str, encoder: &str, source: &str) -> String {
    let default = || format!("{encoder}({source})");
    match (node, field) {
        ("MethodDefinition" | "TsMethodDefinition", "value") => {
            format!("{encoder}({source}, \"unique\")")
        }
        ("ObjectProperty", "value") => format!(
            "{source}.type === \"FunctionExpression\" && (n.method || n.kind === \"get\" || n.kind === \"set\") ? encFunction({source}, \"unique\") : {encoder}({source})"
        ),
        ("MemberExpression", "property") => {
            format!("n.computed ? encExpr({source}) : {encoder}({source})")
        }
        (
            "MethodDefinition"
            | "TsMethodDefinition"
            | "PropertyDefinition"
            | "ObjectProperty"
            | "BindingProperty"
            | "TsPropertySignature"
            | "TsMethodSignature",
            "key",
        ) => format!("n.computed ? encExpr({source}) : {encoder}(propertyKeyNode({source}))"),
        _ => default(),
    }
}

fn field_source(node: &str, field: &str) -> String {
    let raw = field.strip_prefix("r#").unwrap_or(field);
    let js = if node == "VariableDeclaration" && raw == "declarators" {
        "declarations".into()
    } else if node == "TsEnumDeclaration" && raw == "is_const" {
        "const".into()
    } else {
        raw.to_case(Case::Camel)
    };

    match (node, raw) {
        ("Program" | "FunctionBody" | "TsModuleBlock", "directives") => "_body".into(),
        ("Program" | "FunctionBody" | "TsModuleBlock", "body") => "_body".into(),
        ("FormalParameter", "pattern") => "_pattern".into(),
        ("FormalParameter", "initializer") => "_initializer".into(),
        ("FormalParameter", "type_annotation" | "optional") => format!("_pattern.{js}"),
        ("VariableDeclarator", "type_annotation") => "n.id?.typeAnnotation".into(),
        ("CatchClause", "type_annotation") => "n.param?.typeAnnotation".into(),
        ("TsIndexSignatureParameter", "name") => "n".into(),
        (
            "Function"
            | "TsFunction"
            | "TsFunctionType"
            | "TsMethodSignature"
            | "TsCallSignatureDeclaration",
            "this_param",
        ) => "_thisParam".into(),
        (
            "Function"
            | "TsFunction"
            | "TsFunctionType"
            | "TsMethodSignature"
            | "TsCallSignatureDeclaration",
            "params",
        ) => "n.params".into(),
        ("FormalParameters", "items") => "_values".into(),
        ("FormalParameters", "rest") => "_rest".into(),
        ("FormalParameters", "kind") => "kind".into(),
        ("ArrayPattern", "elements") => "_values".into(),
        ("ArrayPattern", "rest") => "_rest".into(),
        ("ObjectPattern", "properties") => "_values".into(),
        ("ObjectPattern", "rest") => "_rest".into(),
        ("Function", "function_type") => {
            "n.type === \"FunctionExpression\" ? \"FunctionExpression\" : \"FunctionDeclaration\""
                .into()
        }
        ("Class", "class_type") => {
            "n.type === \"ClassExpression\" ? \"ClassExpression\" : \"ClassDeclaration\"".into()
        }
        ("Directive", "expression") => "_directiveExpression".into(),
        ("Directive", "value") => "n.directive".into(),
        ("NumericLiteral", "kind") => "numericKind(_numericRaw)".into(),
        ("NumericLiteral", "raw") => "_numericRaw".into(),
        ("BigIntLiteral", "raw") => "bigIntRaw(n)".into(),
        ("RegExpLiteral", "pattern") => "n.regex?.pattern ?? n.value?.source ?? \"\"".into(),
        ("RegExpLiteral", "flags") => "n.regex?.flags ?? n.value?.flags ?? \"\"".into(),
        ("TemplateElement", "cooked") => "n.value?.cooked ?? \"\"".into(),
        ("TemplateElement", "raw") => "templateRaw(n.value?.raw ?? \"\")".into(),
        ("TemplateElement", "is_cooked_undefined") => "n.value?.cooked == null".into(),
        ("PropertyDefinition", "accessor") => {
            "n.type === \"AccessorProperty\" || n.type === \"TSAbstractAccessorProperty\"".into()
        }
        ("PropertyDefinition" | "MethodDefinition" | "TsMethodDefinition", "abstract") => {
            "n.type.startsWith(\"TSAbstract\")".into()
        }
        ("BindingProperty", "shorthand") => "n.shorthand".into(),
        ("JsxText", "value") => "jsxTextValue(n)".into(),
        ("TsMappedType", "optional") => "n.optional === false ? null : n.optional".into(),
        _ => format!("n.{js}"),
    }
}

fn has_this_param(node: &str) -> bool {
    matches!(
        node,
        "Function"
            | "TsFunction"
            | "TsFunctionType"
            | "TsMethodSignature"
            | "TsCallSignatureDeclaration"
    )
}

fn is_ts_field(node: &str, field: &str, ty: &AstType, schema: &Schema) -> bool {
    let field = field.strip_prefix("r#").unwrap_or(field);
    if let AstType::Option(option) = ty
        && schema.types[option.inner_type_id].name().starts_with("Ts")
    {
        return true;
    }
    matches!(
        field,
        "declare"
            | "definite"
            | "abstract"
            | "override"
            | "readonly"
            | "accessibility"
            | "import_kind"
            | "export_kind"
            | "this_param"
    ) || matches!(
        (node, field),
        ("Class", "implements")
            | ("FormalParameter", "optional")
            | ("MethodDefinition" | "PropertyDefinition", "optional")
    )
}

fn span_expression(node: &str) -> (&'static str, &'static str) {
    if node == "FormalParameters" {
        ("_start", "_end")
    } else {
        // Keep span loads local to each node shape; allocNode converts them to u32.
        ("n.start", "n.end")
    }
}

fn write_special_prelude(output: &mut String, name: &str, is_ts: bool) {
    match name {
        "Program" | "FunctionBody" | "TsModuleBlock" => output.push_str(
            r#"    const _body = n.body;
    const _length = _body?.length ?? 0;
    let _directiveCount = 0;
    while (_directiveCount < _length) {
      const statement = _body[_directiveCount];
      if (statement?.type !== "ExpressionStatement" ||
          typeof statement.directive !== "string" ||
          statement.expression?.type !== "Literal" ||
          typeof statement.expression.value !== "string") break;
      _directiveCount++;
    }
"#,
        ),
        "Directive" => output.push_str(
            r#"    const _directiveRaw = n.expression?.raw;
    const _directiveQuote = _directiveRaw?.[0];
    const _directiveExpression =
      typeof _directiveRaw === "string" && _directiveRaw.length >= 2 &&
      (_directiveQuote === "\"" || _directiveQuote === "'") &&
      _directiveRaw[_directiveRaw.length - 1] === _directiveQuote &&
      typeof n.directive === "string" &&
      _directiveRaw.length === n.directive.length + 2 &&
      _directiveRaw.startsWith(n.directive, 1) &&
      directiveRawValue(_directiveRaw, n.directive) === n.expression?.value
        ? n.expression
        : { type: "Literal", start: n.expression.start, end: n.expression.end, value: n.expression.value, raw: "" };
"#,
        ),
        "BigIntLiteral" => output.push_str(
            r#"    const _bigIntValue = bigIntValue(n);
    if (_bigIntValue < 0n) {
      const absolute = -_bigIntValue;
      return encUnaryExpression({
        type: "UnaryExpression",
        start: n.start,
        end: n.end,
        operator: "-",
        argument: { type: "Literal", start: n.start, end: n.end, value: absolute, bigint: String(absolute), raw: null },
      });
    }
"#,
        ),
        "FormalParameter" => output.push_str(
            r#"    const _hasInitializer = n.type === "AssignmentPattern";
    const _pattern = _hasInitializer ? n.left : n;
    const _initializer = _hasInitializer ? n.right : null;
"#,
        ),
        "Function" if !is_ts => {}
        "Function"
        | "TsFunction"
        | "TsFunctionType"
        | "TsMethodSignature"
        | "TsCallSignatureDeclaration" => output.push_str(
            r#"    const _first = n.params?.[0];
    const _thisParam = _first?.type === "Identifier" && _first.name === "this" ? _first : null;
    const _paramStart = _thisParam === null ? 0 : 1;
"#,
        ),
        "FormalParameters" => {
            write_rest_array_prelude(output, "n", "from", "encFormalParameterItem", true)
        }
        "ArrayPattern" => write_array_pattern_prelude(output),
        "ObjectPattern" => {
            write_rest_array_prelude(output, "n.properties", "0", "encBindingProperty", false)
        }
        "NumericLiteral" => {
            output.push_str("    const _numericRaw = n.raw == null ? null : numericRaw(n);\n")
        }
        _ => {}
    }
}

fn write_array_pattern_prelude(output: &mut String) {
    output.push_str(
        r#"    const _values = n.elements;
    const _length = _values?.length ?? 0;
    const _last = _values?.[_length - 1];
    const _rest = _last?.type === "RestElement" ? _last : null;
    const _itemCount = _length - (_rest === null ? 0 : 1);
    const _itemsStart = _itemCount ? allocExtra(_itemCount) : 0;
    for (let index = 0; index < _itemCount; index++) {
      const value = _values[index];
      const id = value == null ? NULL : encBindingPattern(value);
      setExtraU32(_itemsStart + index, 0, id);
    }
"#,
    );
}

fn write_rest_array_prelude(
    output: &mut String,
    values: &str,
    from: &str,
    encoder: &str,
    spans: bool,
) {
    writeln!(output, "    const _values = {values};").unwrap();
    output.push_str("    const _length = _values?.length ?? 0;\n");
    writeln!(output, "    let _itemCount = _length - {from};").unwrap();
    output.push_str("    let _rest = null;\n");
    writeln!(output, "    for (let i = {from}; i < _length; i++) {{").unwrap();
    output.push_str(
        r#"      const value = _values[i];
      if (value?.type === "RestElement") {
        _rest = value;
        _itemCount--;
      }
    }
"#,
    );
    if spans {
        writeln!(
            output,
            "    const _start = _length > {from} ? _values[{from}].start : 0;"
        )
        .unwrap();
        writeln!(
            output,
            "    const _end = _length > {from} ? _values[_length - 1].end : 0;"
        )
        .unwrap();
    }
    output.push_str("    const _itemsStart = _itemCount ? allocExtra(_itemCount) : 0;\n    let slot = _itemsStart;\n");
    writeln!(output, "    for (let i = {from}; i < _length; i++) {{").unwrap();
    output.push_str(
        "      const value = _values[i];\n      if (value?.type !== \"RestElement\") {\n",
    );
    writeln!(output, "        const id = {encoder}(value);").unwrap();
    output.push_str("        setExtraU32(slot++, 0, id);\n      }\n    }\n");
}

struct Dispatch {
    order: Vec<String>,
    groups: HashMap<String, Vec<String>>,
}

impl Dispatch {
    fn new(type_id: TypeId, schema: &Schema, is_ts: bool) -> Self {
        let mut concrete = Vec::new();
        collect_concrete(type_id, schema, &mut HashSet::new(), &mut concrete);
        Self::from_concrete(concrete, is_ts)
    }

    fn from_concrete(concrete: Vec<String>, is_ts: bool) -> Self {
        let mut groups: HashMap<String, Vec<String>> = HashMap::new();
        let mut order = Vec::new();
        for concrete_name in concrete {
            if !is_ts && concrete_name.starts_with("Ts") {
                continue;
            }
            for estree in accepted_estree_types(&concrete_name) {
                if !is_ts && estree.starts_with("TS") {
                    continue;
                }
                if !groups.contains_key(&estree) {
                    order.push(estree.clone());
                }
                let values = groups.entry(estree).or_default();
                if !values.contains(&concrete_name) {
                    values.push(concrete_name.clone());
                }
            }
        }
        Self { order, groups }
    }
}

struct EnumDispatch {
    name: String,
    direct: Dispatch,
    nested: Vec<(String, Dispatch)>,
}

struct EncoderDispatch {
    is_ts: bool,
    enums: Vec<EnumDispatch>,
}

impl EncoderDispatch {
    fn new(schema: &Schema, is_ts: bool) -> Self {
        let enums = schema
            .types
            .iter()
            .filter_map(|ty| {
                let AstType::Enum(ast) = ty else {
                    return None;
                };
                if !is_ts && ast.name.starts_with("Ts") {
                    return None;
                }
                let mut concrete = Vec::new();
                let mut nested = Vec::new();
                for variant in &ast.variants {
                    let Some(type_id) = variant.type_id else {
                        continue;
                    };
                    match &schema.types[type_id] {
                        AstType::Struct(child) => concrete.push(child.name.clone()),
                        AstType::Enum(child) => {
                            let dispatch = Dispatch::new(type_id, schema, is_ts);
                            if !dispatch.order.is_empty() {
                                nested.push((child.name.clone(), dispatch));
                            }
                        }
                        _ => {}
                    }
                }
                let mut direct = Dispatch::from_concrete(concrete, is_ts);
                // Function and class structs store both forms; the enum supplies
                // their grammar role at each field boundary.
                match ast.name.as_str() {
                    "Expr" => direct.order.retain(|name| {
                        !matches!(name.as_str(), "FunctionDeclaration" | "ClassDeclaration")
                    }),
                    "Decl" | "ExportDefaultDeclarationKind" => direct.order.retain(|name| {
                        !matches!(
                            name.as_str(),
                            "FunctionExpression"
                                | "ClassExpression"
                                | "TSEmptyBodyFunctionExpression"
                        )
                    }),
                    _ => {}
                }
                Some(EnumDispatch {
                    name: ast.name.clone(),
                    direct,
                    nested,
                })
            })
            .collect();
        Self { is_ts, enums }
    }

    fn encoder_name(&self, name: &str) -> String {
        format!("enc{name}")
    }
}

fn write_enum_encoders(output: &mut String, dispatch: &EncoderDispatch) {
    for current in &dispatch.enums {
        let name = &current.name;
        writeln!(output, "  function enc{name}(n) {{").unwrap();
        if name == "JsxAttributeValue" {
            output.push_str("    if (n.type === \"Literal\" && typeof n.value === \"string\") return encStringLiteral({ type: \"Literal\", start: n.start, end: n.end, value: n.value, raw: jsxStringRaw(n) });\n");
        }
        let mut cases = Vec::new();
        for estree in &current.direct.order {
            cases.push((estree, None));
        }
        if current.nested.len() != 1 {
            let mut emitted = current.direct.order.iter().cloned().collect::<HashSet<_>>();
            for (nested, inner) in &current.nested {
                for estree in &inner.order {
                    if emitted.insert(estree.clone()) {
                        cases.push((estree, Some(nested)));
                    }
                }
            }
        }
        cases.sort_by_key(|(estree, _)| {
            ESTREE_TYPE_ORDER
                .iter()
                .position(|candidate| candidate == estree)
                .unwrap()
        });
        output.push_str("    switch (n.type) {\n");
        for (estree, nested) in cases {
            if let Some(nested) = nested {
                writeln!(output, "      case \"{estree}\": return enc{nested}(n);").unwrap();
            } else {
                writeln!(output, "      case \"{estree}\":").unwrap();
                write_dispatch(output, estree, &current.direct.groups[estree]);
            }
        }
        if let [(nested, _)] = current.nested.as_slice() {
            writeln!(output, "      default: return enc{nested}(n);").unwrap();
        } else {
            output.push_str(
                "      default: throw new TypeError(`Unsupported ESTree node type ${n.type}`);\n",
            );
        }
        output.push_str("    }\n  }\n\n");
    }
}

fn write_lazy_patch_helpers(output: &mut String, schema: &Schema, is_ts: bool, dispatch: &EncoderDispatch) {
    let structs: Vec<(usize, &AstStruct)> = schema
        .types
        .iter()
        .filter_map(|ty| match ty {
            AstType::Struct(ast) => Some(ast),
            _ => None,
        })
        .enumerate()
        .collect();

    // 1. detectBufferTs: quickly checks if a TS-parsed buffer actually uses TS features.
    if is_ts {
        writeln!(output, "  function detectBufferTs(kBuf, fBuf, pView, eView, count) {{").unwrap();
        writeln!(output, "    for (let i = 0; i < count; i++) {{").unwrap();
        writeln!(output, "      const k = kBuf[i];").unwrap();
        writeln!(output, "      switch (k) {{").unwrap();
        for &(kind, ast) in &structs {
            if ast.name.starts_with("Ts") {
                writeln!(output, "        case {kind}: return 1;").unwrap();
                continue;
            }
            let mut checks = Vec::new();
            let mut needs_extra = false;
            for (fi, field) in ast.fields.iter().enumerate() {
                if field.attrs.estree_skip {
                    continue;
                }
                let ty = &schema.types[field.type_id];
                let ts_field = is_ts_field(&ast.name, &field.name, ty, schema)
                    || (field.name == "decorators"
                        && matches!(ast.name.as_str(), "FormalParameter" | "FormalParameterRest"));
                if !ts_field {
                    continue;
                }
                if let FieldLocation::Flags { shift, mask } = ast.layout.fields[fi] {
                    if shift == 0 {
                        checks.push(format!("(fBuf[i] & {mask}) !== 0"));
                    } else {
                        checks.push(format!("((fBuf[i] >> {shift}) & {mask}) !== 0"));
                    }
                    continue;
                }
                let (view, off) = match ast.layout.fields[fi] {
                    FieldLocation::Payload { offset, .. } => ("pView", format!("i * 8 + {offset}")),
                    FieldLocation::Extra { index } => {
                        needs_extra = true;
                        ("eView", format!("(ex + {index}) * 4"))
                    }
                    FieldLocation::Flags { .. } => unreachable!(),
                };
                match ty {
                    AstType::Option(_) => {
                        checks.push(format!("{view}.getUint32({off}, true) !== NULL"));
                    }
                    AstType::SubRange(_) => {
                        checks.push(format!(
                            "{view}.getUint32({off}, true) !== {view}.getUint32({off} + 4, true)"
                        ));
                    }
                    AstType::Primitive(_) => {
                        checks.push(format!("{view}.getUint8({off}) !== 0"));
                    }
                    _ => {}
                }
            }
            if !checks.is_empty() {
                let extra_decl = if needs_extra {
                    let eo = ast.layout.extra_start_offset().unwrap();
                    format!("const ex = pView.getUint32(i * 8 + {eo}, true); ")
                } else {
                    String::new()
                };
                writeln!(
                    output,
                    "        case {kind}: {{ {extra_decl}if ({}) return 1; break; }}",
                    checks.join(" || ")
                )
                .unwrap();
            }
        }
        writeln!(output, "      }}\n    }}\n    return 0;\n  }}\n").unwrap();
    }

    // 2. Per-kind inline dirty patchers: when only inline payload/flag/span fields are dirty,
    //    copy the untouched base node slot and re-encode only the dirty fields without hydrating
    //    or re-encoding untouched children or extra-data lists.
    let field_bits_by_struct = super::estree_decoder::lazy_field_bits(schema, is_ts);
    let mut inline_patch_masks: std::collections::HashMap<usize, u32> =
        std::collections::HashMap::new();
    for &(kind, ast) in &structs {
        if !is_ts && ast.name.starts_with("Ts") {
            continue;
        }
        let name = ast.name.as_str();
        if matches!(
            name,
            "Program"
                | "FunctionBody"
                | "TsModuleBlock"
                | "Directive"
                | "ExpressionStatement"
                | "BigIntLiteral"
                | "StringLiteral"
                | "NumericLiteral"
                | "BooleanLiteral"
                | "NullLiteral"
                | "RegExpLiteral"
                | "TemplateElement"
                | "FormalParameter"
                | "FormalParameters"
                | "Function"
                | "TsFunction"
                | "TsFunctionType"
                | "TsMethodSignature"
                | "TsCallSignatureDeclaration"
                | "ArrayPattern"
                | "ObjectPattern"
                | "PropertyDefinition"
                | "TsIndexSignatureParameter"
                | "TsModuleDeclaration"
        ) {
            continue;
        }
        let Some(bits_map) = field_bits_by_struct.get(name) else {
            continue;
        };

        // Any ESTree property referenced by an Extra field or SubRange cannot be patched inline.
        let mut blocked_props = std::collections::HashSet::new();
        for (fi, field) in ast.fields.iter().enumerate() {
            if field.attrs.estree_skip {
                continue;
            }
            let ty = &schema.types[field.type_id];
            let ts_field = is_ts_field(name, &field.name, ty, schema);
            if !is_ts && ts_field {
                continue;
            }
            let is_inline_loc = matches!(
                ast.layout.fields[fi],
                FieldLocation::Payload { .. } | FieldLocation::Flags { .. }
            );
            if !is_inline_loc || matches!(ty, AstType::SubRange(_)) {
                let src = field_source(name, &field.name);
                for prop in bits_map.keys() {
                    if src.contains(&format!("n.{prop}")) {
                        blocked_props.insert(prop.clone());
                    }
                }
            }
        }

        let mut inline_fields = Vec::new();
        let mut inline_mask = 2u32 | 4u32; // start | end
        for (fi, field) in ast.fields.iter().enumerate() {
            if field.attrs.estree_skip {
                continue;
            }
            let ty = &schema.types[field.type_id];
            let ts_field = is_ts_field(name, &field.name, ty, schema);
            if !is_ts && ts_field {
                continue;
            }
            if matches!(ty, AstType::SubRange(_)) {
                continue;
            }
            let location = ast.layout.fields[fi];
            if !matches!(
                location,
                FieldLocation::Payload { .. } | FieldLocation::Flags { .. }
            ) {
                continue;
            }
            let source = field_source(name, &field.name);
            let Some(prop) = source.strip_prefix("n.") else {
                continue;
            };
            if !prop
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '$')
            {
                continue;
            }
            if blocked_props.contains(prop) {
                continue;
            }
            let Some(&bit) = bits_map.get(prop) else {
                continue;
            };
            inline_mask |= bit;
            inline_fields.push((fi, field, ty, source, location, bit, ts_field));
        }

        if inline_fields.is_empty() {
            continue;
        }
        inline_patch_masks.insert(kind, inline_mask);

        writeln!(output, "  function patch{name}(n, origId, dirty) {{").unwrap();
        if name.starts_with("Ts") {
            writeln!(output, "    isTs = 1;").unwrap();
        }
        writeln!(output, "    const a = activeLazyAst;").unwrap();
        writeln!(output, "    const sp = (a.spans + origId * 8) >> 2;").unwrap();
        writeln!(
            output,
            "    const index = allocNode({kind}, (dirty & 2) !== 0 ? n.start : a.i32[sp], (dirty & 4) !== 0 ? n.end : a.i32[sp + 1]);"
        )
        .unwrap();
        writeln!(output, "    const pBase = (a.payloads + origId * 8) >> 2;").unwrap();
        writeln!(output, "    const pOff = (index - nodeBase) * 8;").unwrap();
        writeln!(output, "    nodeFlags[index - nodeBase] = a.bytes[a.nodeFlags + origId];").unwrap();
        writeln!(output, "    payload.setInt32(pOff, a.i32[pBase], true);").unwrap();
        writeln!(output, "    payload.setInt32(pOff + 4, a.i32[pBase + 1], true);").unwrap();

        for (fi, field, ty, source, location, bit, ts_field) in inline_fields {
            let value = encode_expression(name, &field.name, ty, schema, dispatch, &source);
            let local = format!("v_{fi}");
            writeln!(output, "    if ((dirty & {bit}) !== 0) {{").unwrap();
            writeln!(output, "      const {local} = {value};").unwrap();
            if is_ts && !name.starts_with("Ts") && ts_field && matches!(ty, AstType::Primitive(_)) {
                writeln!(output, "      isTs |= {local};").unwrap();
            }
            if let FieldLocation::Flags { shift, mask } = location {
                let clear_mask = (mask as u32) << shift;
                writeln!(
                    output,
                    "      nodeFlags[index - nodeBase] &= ~{clear_mask};"
                )
                .unwrap();
            }
            let mut field_out = String::new();
            write_value(&mut field_out, ty, schema, &local, &source, None, location);
            for line in field_out.lines() {
                writeln!(output, "  {line}").unwrap();
            }
            writeln!(output, "    }}").unwrap();
        }
        writeln!(output, "    return index;").unwrap();
        writeln!(output, "  }}\n").unwrap();
    }

    // 3. encodeDirtyNode & patchDirtyState: re-encodes a single dirty LazyNodeState.
    writeln!(output, "  function encodeDirtyNode(s) {{").unwrap();
    writeln!(output, "    const origId = s._id;").unwrap();
    writeln!(output, "    const node = s._node;").unwrap();
    writeln!(output, "    const dirty = s._dirty;").unwrap();
    writeln!(output, "    patchSelfId = origId;").unwrap();
    writeln!(output, "    let tmpId;").unwrap();
    writeln!(output, "    switch (s._kind) {{").unwrap();
    for &(kind, ast) in &structs {
        if !is_ts && ast.name.starts_with("Ts") {
            continue;
        }
        let name = ast.name.as_str();
        if name == "FormalParameters" {
            continue;
        }
        let call = match name {
            "StringLiteral" | "NumericLiteral" | "BigIntLiteral" | "BooleanLiteral"
            | "NullLiteral" | "RegExpLiteral" => "encLiteralNode(node)".to_string(),
            "Directive" | "ExpressionStatement" => {
                "node.directive != null && node.expression?.type === \"Literal\" && typeof node.expression.value === \"string\" ? encDirective(node) : encExpressionStatement(node)"
                    .to_string()
            }
            "TemplateElement" => "encTemplateElement(node, activeLazyAst.isTs)".to_string(),
            _ => format!("enc{name}(node)"),
        };
        if let Some(&mask) = inline_patch_masks.get(&kind) {
            writeln!(
                output,
                "      case {kind}: tmpId = (dirty & ~{mask}) === 0 ? patch{name}(node, origId, dirty) : {call}; break;"
            )
            .unwrap();
        } else {
            writeln!(output, "      case {kind}: tmpId = {call}; break;").unwrap();
        }
    }
    writeln!(
        output,
        "      default: throw new TypeError(`Unsupported dirty AST node kind ${{s._kind}}`);"
    )
    .unwrap();
    writeln!(output, "    }}").unwrap();
    writeln!(output, "    patchSelfId = -1;").unwrap();
    writeln!(output, "    return tmpId;").unwrap();
    writeln!(output, "  }}\n").unwrap();

    writeln!(output, "  function patchDirtyState(s) {{").unwrap();
    writeln!(output, "    const origId = s._id;").unwrap();
    writeln!(output, "    const tmpId = encodeDirtyNode(s);").unwrap();
    writeln!(output, "    if (tmpId !== origId) {{").unwrap();
    writeln!(output, "      spans[origId * 2] = spans[tmpId * 2];").unwrap();
    writeln!(output, "      spans[origId * 2 + 1] = spans[tmpId * 2 + 1];").unwrap();
    writeln!(output, "      kinds[origId] = kinds[tmpId];").unwrap();
    writeln!(output, "      nodeFlags[origId] = nodeFlags[tmpId];").unwrap();
    writeln!(output, "      const pBytes = new Uint8Array(payloadBuffer);").unwrap();
    writeln!(output, "      pBytes.copyWithin(origId * 8, tmpId * 8, tmpId * 8 + 8);").unwrap();
    writeln!(output, "      if (tmpId === nodeCount - 1) {{").unwrap();
    writeln!(output, "        pBytes.fill(0, tmpId * 8, tmpId * 8 + 8);").unwrap();
    writeln!(output, "        nodeCount--;").unwrap();
    writeln!(output, "      }}").unwrap();
    writeln!(output, "    }}").unwrap();
    writeln!(output, "  }}\n").unwrap();

    // 3. _encodeLazy: zero-copy when clean, bulk-copy + incremental dirty patch when mutated.
    let ts_detect_clean = if is_ts {
        "ast.isTs ? detectBufferTs(baseKinds, baseFlags, new DataView(ast.bytes.buffer, ast.bytes.byteOffset + ast.payloads, ast.nodeCount * 8), new DataView(ast.bytes.buffer, ast.bytes.byteOffset + ast.extra, ast.extraCount * 4), ast.nodeCount) : 0"
    } else {
        "0"
    };
    let ts_detect_dirty = if is_ts {
        "isTs || (ast.isTs ? detectBufferTs(kinds, nodeFlags, payload, extra, nodeCount) : 0)"
    } else {
        "0"
    };
    writeln!(
        output,
        r#"  const EMPTY_U8 = new Uint8Array(0);
  function _encodeLazy(program, ast) {{
    ast.syncDirtyLists();
    const sourceBytes = ast.sourceLength === 0 ? EMPTY_U8 : ast.getSourceBytes();
    const baseSourceLen = sourceBytes.length;
    const basePoolLen = ast.stringPoolLength;
    const basePool = ast.bytes.subarray(ast.strings, ast.strings + basePoolLen);
    const baseFirstNonAscii = ast.dv.getUint32(36, true);
    const sourceType = enumValue("SourceType", program.sourceType);

    if (ast.dirtyNodes.length === 0) {{
      const baseSpans = ast.bytes.subarray(ast.spans, ast.spans + ast.nodeCount * 8);
      const baseKinds = ast.bytes.subarray(ast.kinds, ast.kinds + ast.nodeCount);
      const baseFlags = ast.bytes.subarray(ast.nodeFlags, ast.nodeFlags + ast.nodeCount);
      const basePayloads = ast.bytes.subarray(ast.payloads, ast.payloads + ast.nodeCount * 8);
      const baseExtra = ast.bytes.subarray(ast.extra, ast.extra + ast.extraCount * 4);
      const aligned = NATIVE_LITTLE_ENDIAN &&
        ((ast.bytes.byteOffset + ast.spans) & 7) === 0 &&
        ((ast.bytes.byteOffset + ast.payloads) & 7) === 0 &&
        ((ast.bytes.byteOffset + ast.extra) & 3) === 0;
      const outSpans = aligned ? baseSpans : new Uint8Array(baseSpans);
      const outPayloads = aligned ? basePayloads : new Uint8Array(basePayloads);
      const outExtra = aligned ? baseExtra : new Uint8Array(baseExtra);
      let outStrings;
      if (basePoolLen === 0) {{
        outStrings = sourceBytes;
      }} else {{
        outStrings = new Uint8Array(baseSourceLen + basePoolLen);
        outStrings.set(sourceBytes, 0);
        outStrings.set(basePool, baseSourceLen);
      }}
      const header = new Uint8Array(HEADER_SIZE);
      const hView = new DataView(header.buffer);
      const tsFlag = {ts_detect_clean};
      hView.setUint32(0, ast.nodeCount, true);
      hView.setUint32(4, ast.extraCount, true);
      hView.setUint32(8, basePoolLen, true);
      hView.setUint32(12, baseSourceLen, true);
      hView.setUint32(16, 0, true);
      hView.setUint32(20, 0, true);
      hView.setUint32(24, 0, true);
      hView.setUint32(28, ast.programIndex, true);
      hView.setUint32(32, sourceType | ((tsFlag !== 0) << 2), true);
      hView.setUint32(36, baseFirstNonAscii, true);
      return [header, outSpans, baseKinds, baseFlags, outPayloads, outExtra, outStrings];
    }}

    const dirtyList = ast.dirtyNodes.slice().sort((a, b) => a._id - b._id);
    const minNodes = ast.nodeCount + dirtyList.length * 4 + 64;
    const minExtra = ast.extraCount + dirtyList.length * 4 + 64;
    const minPool = baseSourceLen + basePoolLen + 4096;
    const buffers = reusableBuffers ?? createBuffers(minNodes * 7);
    reusableBuffers = undefined;
    ({{
      nodeCapacity, spans, kinds, nodeFlags, payloadBuffer, payload,
      extraCapacity, extraBuffer, extra, poolCapacity, pool,
    }} = buffers);
    if (nodeCapacity < minNodes) {{
      while (nodeCapacity < minNodes) nodeCapacity *= 2;
      spans = new Uint32Array(nodeCapacity * 2);
      kinds = new Uint8Array(nodeCapacity);
      nodeFlags = new Uint8Array(nodeCapacity);
      payloadBuffer = new ArrayBuffer(nodeCapacity * 8);
      payload = new DataView(payloadBuffer);
    }}
    if (extraCapacity < minExtra) {{
      while (extraCapacity < minExtra) extraCapacity *= 2;
      extraBuffer = new ArrayBuffer(extraCapacity * 4);
      extra = new DataView(extraBuffer);
    }}
    if (poolCapacity < minPool) {{
      while (poolCapacity < minPool) poolCapacity *= 2;
      pool = new Uint8Array(poolCapacity);
    }}

    // Zero any trailing reused slots and bulk-copy base sections once.
    const prevNodeCount = buffers.nodeCount;
    const prevExtraCount = buffers.extraCount;
    const pBytes = new Uint8Array(payloadBuffer);
    const eBytes = new Uint8Array(extraBuffer);
    if (prevNodeCount > ast.nodeCount) pBytes.fill(0, ast.nodeCount * 8, prevNodeCount * 8);
    if (prevExtraCount > ast.extraCount) eBytes.fill(0, ast.extraCount * 4, prevExtraCount * 4);

    if (NATIVE_LITTLE_ENDIAN) {{
      new Uint8Array(spans.buffer, 0, ast.nodeCount * 8).set(
        ast.bytes.subarray(ast.spans, ast.spans + ast.nodeCount * 8),
      );
    }} else {{
      for (let i = 0; i < ast.nodeCount * 2; i++) {{
        spans[i] = ast.dv.getUint32(ast.spans + i * 4, true);
      }}
    }}
    kinds.set(ast.bytes.subarray(ast.kinds, ast.kinds + ast.nodeCount), 0);
    nodeFlags.set(ast.bytes.subarray(ast.nodeFlags, ast.nodeFlags + ast.nodeCount), 0);
    pBytes.set(ast.bytes.subarray(ast.payloads, ast.payloads + ast.nodeCount * 8), 0);
    eBytes.set(ast.bytes.subarray(ast.extra, ast.extra + ast.extraCount * 4), 0);
    pool.set(sourceBytes, 0);
    if (basePoolLen > 0) pool.set(basePool, baseSourceLen);

    nodeBase = 0;
    extraBase = 0;
    poolBase = 0;
    nodeCount = ast.nodeCount;
    extraCount = ast.extraCount;
    poolLength = baseSourceLen + basePoolLen;
    hasWtf8 = false;
    isTs = 0;
    firstNonAsciiPos = baseFirstNonAscii;
    activeLazyAst = ast;
    patchSelfId = -1;

    for (let i = 0; i < dirtyList.length; i++) {{
      patchDirtyState(dirtyList[i]);
    }}

    const header = buffers.header;
    const view = new DataView(header.buffer);
    const tsFlag = {ts_detect_dirty};
    view.setUint32(0, nodeCount, true);
    view.setUint32(4, extraCount, true);
    view.setUint32(8, hasWtf8 ? poolLength : poolLength - baseSourceLen, true);
    view.setUint32(12, hasWtf8 ? 0 : baseSourceLen, true);
    view.setUint32(16, 0, true);
    view.setUint32(20, 0, true);
    view.setUint32(24, 0, true);
    view.setUint32(28, ast.programIndex, true);
    view.setUint32(32, sourceType | ((tsFlag !== 0) << 2), true);
    view.setUint32(36, hasWtf8 ? 0 : baseFirstNonAscii, true);

    let spanBytes = new Uint8Array(spans.buffer, 0, nodeCount * 8);
    if (!NATIVE_LITTLE_ENDIAN) {{
      spanBytes = new Uint8Array(nodeCount * 8);
      const spanView = new DataView(spanBytes.buffer);
      for (let index = 0; index < nodeCount * 2; index++) {{
        spanView.setUint32(index * 4, spans[index], true);
      }}
    }}
    const parts = [
      header,
      spanBytes,
      kinds.subarray(0, nodeCount),
      nodeFlags.subarray(0, nodeCount),
      new Uint8Array(payloadBuffer, 0, nodeCount * 8),
      new Uint8Array(extraBuffer, 0, extraCount * 4),
      pool.subarray(0, poolLength),
    ];
    const bufferCapacityBytes = spans.byteLength + kinds.byteLength + nodeFlags.byteLength +
      payloadBuffer.byteLength + extraBuffer.byteLength + pool.byteLength;
    if (bufferCapacityBytes <= MAX_ENCODER_CACHE_BYTES) {{
      Object.assign(buffers, {{
        nodeCapacity, spans, kinds, nodeFlags, payloadBuffer, payload, nodeCount,
        extraCapacity, extraBuffer, extra, extraCount, poolCapacity, pool,
      }});
      reusableBuffers = buffers;
    }}
    return parts;
  }}

  const deltaHeaderBytes = new Uint8Array(32);
  const deltaHeaderU32 = new Uint32Array(deltaHeaderBytes.buffer);
  let patchPairs = new Uint32Array(64);
  let deltaOut = new Uint8Array(4096);
  let deltaOutDv = new DataView(deltaOut.buffer);

  function _encodeLazyDelta(program) {{
    if (!NATIVE_LITTLE_ENDIAN) return null;
    const rootState = program?.[LAZY_NODE];
    if (!rootState || rootState._id !== rootState._ast.programIndex) return null;
    const ast = rootState._ast;
    if (ast.sourceLength === 0) return null;
    ast.syncDirtyLists();
    const sourceBytes = ast.getSourceBytes();
    const sourceType = enumValue("SourceType", program.sourceType);
    const flags = sourceType | (ast.flags & ~3);

    if (ast.dirtyNodes.length === 0) {{
      deltaHeaderU32[0] = 0;
      deltaHeaderU32[1] = 0;
      deltaHeaderU32[2] = 0;
      deltaHeaderU32[3] = 0;
      deltaHeaderU32[4] = ast.programIndex;
      deltaHeaderU32[5] = flags;
      return [ast.bytes, sourceBytes, deltaHeaderBytes];
    }}

    const dirtyList = ast.dirtyNodes;
    const buffers = reusableBuffers ?? createBuffers(128);
    reusableBuffers = undefined;
    ({{
      nodeCapacity, spans, kinds, nodeFlags, payloadBuffer, payload,
      extraCapacity, extraBuffer, extra, poolCapacity, pool,
    }} = buffers);
    if (buffers.nodeCount > 0) new Uint8Array(payloadBuffer).fill(0, 0, buffers.nodeCount * 8);
    if (buffers.extraCount > 0) new Uint8Array(extraBuffer).fill(0, 0, buffers.extraCount * 4);

    nodeBase = ast.nodeCount;
    extraBase = ast.extraCount;
    poolBase = sourceBytes.length + ast.stringPoolLength;
    nodeCount = nodeBase;
    extraCount = extraBase;
    poolLength = poolBase;
    hasWtf8 = false;
    isTs = 0;
    firstNonAsciiPos = NULL;
    activeLazyAst = ast;
    patchSelfId = -1;

    const patchCount = dirtyList.length;
    if (patchPairs.length < patchCount * 2) {{
      patchPairs = new Uint32Array(Math.max(patchPairs.length * 2, patchCount * 2));
    }}
    try {{
      for (let i = 0; i < patchCount; i++) {{
        const s = dirtyList[i];
        const tmpId = encodeDirtyNode(s);
        patchPairs[i * 2] = s._id;
        patchPairs[i * 2 + 1] = tmpId - nodeBase;
      }}
    }} finally {{
      const usedNodes = nodeCount - nodeBase;
      const usedExtra = extraCount - extraBase;
      nodeBase = 0;
      extraBase = 0;
      poolBase = 0;
      activeLazyAst = null;
      patchSelfId = -1;
      const bufferCapacityBytes = spans.byteLength + kinds.byteLength + nodeFlags.byteLength +
        payloadBuffer.byteLength + extraBuffer.byteLength + pool.byteLength;
      if (bufferCapacityBytes <= MAX_ENCODER_CACHE_BYTES) {{
        Object.assign(buffers, {{
          nodeCapacity, spans, kinds, nodeFlags, payloadBuffer, payload, nodeCount: usedNodes,
          extraCapacity, extraBuffer, extra, extraCount: usedExtra, poolCapacity, pool,
        }});
        reusableBuffers = buffers;
      }}
    }}

    if (hasWtf8) return null;

    const appendNodeCount = nodeCount - ast.nodeCount;
    const appendExtraCount = extraCount - ast.extraCount;
    const appendStringLen = poolLength - (sourceBytes.length + ast.stringPoolLength);
    const totalLen = 32 + patchCount * 8 + appendNodeCount * 18 + appendExtraCount * 4 + appendStringLen;
    if (deltaOut.length < totalLen) {{
      let cap = deltaOut.length || 4096;
      while (cap < totalLen) cap *= 2;
      deltaOut = new Uint8Array(cap);
      deltaOutDv = new DataView(deltaOut.buffer);
    }}
    deltaOutDv.setUint32(0, patchCount, true);
    deltaOutDv.setUint32(4, appendNodeCount, true);
    deltaOutDv.setUint32(8, appendExtraCount, true);
    deltaOutDv.setUint32(12, appendStringLen, true);
    deltaOutDv.setUint32(16, ast.programIndex, true);
    deltaOutDv.setUint32(20, flags, true);
    deltaOutDv.setUint32(24, 0, true);
    deltaOutDv.setUint32(28, 0, true);
    let pos = 32;
    deltaOut.set(new Uint8Array(patchPairs.buffer, 0, patchCount * 8), pos);
    pos += patchCount * 8;
    if (appendNodeCount > 0) {{
      deltaOut.set(new Uint8Array(spans.buffer, 0, appendNodeCount * 8), pos);
      pos += appendNodeCount * 8;
      deltaOut.set(kinds.subarray(0, appendNodeCount), pos);
      pos += appendNodeCount;
      deltaOut.set(nodeFlags.subarray(0, appendNodeCount), pos);
      pos += appendNodeCount;
      deltaOut.set(new Uint8Array(payloadBuffer, 0, appendNodeCount * 8), pos);
      pos += appendNodeCount * 8;
    }}
    if (appendExtraCount > 0) {{
      deltaOut.set(new Uint8Array(extraBuffer, 0, appendExtraCount * 4), pos);
      pos += appendExtraCount * 4;
    }}
    if (appendStringLen > 0) {{
      deltaOut.set(pool.subarray(0, appendStringLen), pos);
      pos += appendStringLen;
    }}
    return [ast.bytes, sourceBytes, deltaOut.subarray(0, totalLen)];
  }}
"#
    )
    .unwrap();
}

fn write_dispatch(output: &mut String, estree: &str, candidates: &[String]) {
    if let [candidate] = candidates {
        writeln!(output, "        return enc{candidate}(n);").unwrap();
        return;
    }

    if estree == "Literal" {
        let has = |name: &str| candidates.iter().any(|candidate| candidate == name);
        if has("RegExpLiteral") {
            output.push_str(
                "        if (n.regex != null || n.value instanceof RegExp) return encRegExpLiteral(n);\n",
            );
        }
        if has("BigIntLiteral") {
            output.push_str(
                "        if (n.bigint != null || typeof n.value === \"bigint\") return encBigIntLiteral(n);\n",
            );
        }
        if has("StringLiteral") {
            output.push_str(
                "        if (typeof n.value === \"string\") return encStringLiteral(n);\n",
            );
        }
        if has("NumericLiteral") {
            output.push_str(
                "        if (typeof n.value === \"number\") return encNumericLiteral(n);\n",
            );
        }
        if has("BooleanLiteral") {
            output.push_str(
                "        if (typeof n.value === \"boolean\") return encBooleanLiteral(n);\n",
            );
        }
        if has("NullLiteral") {
            output.push_str("        return encNullLiteral(n);\n");
            return;
        }
    }

    if matches!(estree, "MethodDefinition" | "TSAbstractMethodDefinition")
        && candidates
            .iter()
            .any(|candidate| candidate == "TsMethodDefinition")
    {
        if estree == "TSAbstractMethodDefinition" {
            output.push_str("        isTs = 1;\n");
        }
        output.push_str(
            "        if (n.value?.type === \"TSEmptyBodyFunctionExpression\") return encTsMethodDefinition(n);\n",
        );
    }
    if estree == "TSModuleDeclaration"
        && candidates
            .iter()
            .any(|candidate| candidate == "TsGlobalDeclaration")
    {
        output.push_str(
            "        if (n.global || n.kind === \"global\") return encTsGlobalDeclaration(n);\n",
        );
    }
    if let Some(candidate) = candidates.first() {
        writeln!(output, "        return enc{candidate}(n);").unwrap();
    } else {
        output.push_str("        break;\n");
    }
}

fn collect_concrete(
    type_id: TypeId,
    schema: &Schema,
    seen: &mut HashSet<TypeId>,
    output: &mut Vec<String>,
) {
    match &schema.types[type_id] {
        AstType::Struct(ast) => output.push(ast.name.clone()),
        AstType::Enum(ast) => {
            if !seen.insert(type_id) {
                return;
            }
            for variant in &ast.variants {
                if let Some(type_id) = variant.type_id {
                    collect_concrete(type_id, schema, seen, output);
                }
            }
        }
        _ => {}
    }
}

fn accepted_estree_types(name: &str) -> Vec<String> {
    match name {
        "FunctionBody" => vec!["BlockStatement".into()],
        "TsModuleBlock" => vec!["TSModuleBlock".into()],
        "FormalParameter" => vec![
            "Identifier".into(),
            "ArrayPattern".into(),
            "ObjectPattern".into(),
            "AssignmentPattern".into(),
        ],
        "TsIndexSignatureParameter" => vec!["Identifier".into()],
        "Directive" => vec!["ExpressionStatement".into()],
        "StringLiteral" | "NumericLiteral" | "BigIntLiteral" | "BooleanLiteral" | "NullLiteral"
        | "RegExpLiteral" => vec!["Literal".into()],
        "BindingProperty" | "ObjectProperty" => vec!["Property".into()],
        "Function" => vec!["FunctionDeclaration".into(), "FunctionExpression".into()],
        "TsFunction" => vec![
            "TSDeclareFunction".into(),
            "TSEmptyBodyFunctionExpression".into(),
        ],
        "Class" => vec!["ClassDeclaration".into(), "ClassExpression".into()],
        "MethodDefinition" | "TsMethodDefinition" => vec![
            "MethodDefinition".into(),
            "TSAbstractMethodDefinition".into(),
        ],
        "PropertyDefinition" => vec![
            "PropertyDefinition".into(),
            "AccessorProperty".into(),
            "TSAbstractPropertyDefinition".into(),
            "TSAbstractAccessorProperty".into(),
        ],
        "TsGlobalDeclaration" => vec!["TSModuleDeclaration".into()],
        "TsThisParameter" => vec!["Identifier".into()],
        _ => vec![estree_type(name)],
    }
}

fn estree_type(name: &str) -> String {
    match name {
        "BindingRestElement" | "FormalParameterRest" => "RestElement".into(),
        "ObjectProperty" => "Property".into(),
        "IdentifierReference" | "BindingIdentifier" | "IdentifierName" | "LabelIdentifier" => {
            "Identifier".into()
        }
        "TsBigIntKeyword" => "TSBigIntKeyword".into(),
        "TsJsDocNullableType" => "TSJSDocNullableType".into(),
        "TsJsDocNonNullableType" => "TSJSDocNonNullableType".into(),
        "TsJsDocUnknownType" => "TSJSDocUnknownType".into(),
        _ if name.starts_with("Jsx") => format!("JSX{}", &name[3..]),
        _ if name.starts_with("Ts") => format!("TS{}", &name[2..]),
        _ => name.into(),
    }
}

const PREAMBLE: &str = r#"// generated by tasks/ast_tools, do not edit

import { LAZY_NODE } from "./lazy.js";

const NULL = 0xffffffff;
const writeUtf8 = (() => {
  if (typeof Buffer !== "undefined" && typeof Buffer.prototype.write === "function") {
    const write = Buffer.prototype.write;
    // Older Node versions and Buffer polyfills may reject Uint8Array receivers.
    try {
      const probe = new Uint8Array(1);
      if (write.call(probe, "x", 0, 1, "utf8") === 1 && probe[0] === 0x78) return write;
    } catch {}
  }
  const encoder = new TextEncoder();
  return function(value, start, length) {
    return encoder.encodeInto(value, this.subarray(start, start + length)).written;
  };
})();
const HEADER_SIZE = 40;
const NATIVE_LITTLE_ENDIAN =
  new Uint8Array(new Uint32Array([1]).buffer)[0] === 1;
const isWellFormed = String.prototype.isWellFormed
  ? value => value.isWellFormed()
  : value => {
      for (let index = 0; index < value.length; index++) {
        const code = value.charCodeAt(index);
        if (code >= 0xd800 && code <= 0xdbff) {
          const next = value.charCodeAt(++index);
          if (!(next >= 0xdc00 && next <= 0xdfff)) return false;
        } else if (code >= 0xdc00 && code <= 0xdfff) return false;
      }
      return true;
    };

__ENUMS__

// Maximum combined capacity of the reusable data buffers.
const MAX_ENCODER_CACHE_BYTES = 32 * 1024 * 1024;
let reusableBuffers;
let nodeCapacity, spans, kinds, nodeFlags, payloadBuffer, payload;
let extraCapacity, extraBuffer, extra, poolCapacity, pool;
let nodeCount = 0, extraCount = 0, poolLength = 0;
let nodeBase = 0, extraBase = 0, poolBase = 0;
let hasWtf8 = false, firstNonAsciiPos = NULL, isTs = 0;
let activeLazyAst = null, patchSelfId = -1;

function createBuffers(sizeHint) {
  const nodeCapacity = Math.max(512, (sizeHint / 7) | 0);
  const extraCapacity = Math.max(512, (sizeHint / 20) | 0);
  const poolCapacity = Math.max(4096, (sizeHint / 8) | 0);
  const payloadBuffer = new ArrayBuffer(nodeCapacity * 8);
  const extraBuffer = new ArrayBuffer(extraCapacity * 4);
  return {
    nodeCapacity, extraCapacity, poolCapacity,
    spans: new Uint32Array(nodeCapacity * 2),
    kinds: new Uint8Array(nodeCapacity),
    nodeFlags: new Uint8Array(nodeCapacity),
    payloadBuffer, payload: new DataView(payloadBuffer),
    extraBuffer, extra: new DataView(extraBuffer),
    pool: new Uint8Array(poolCapacity),
    header: new Uint8Array(HEADER_SIZE),
    nodeCount: 0, extraCount: 0,
  };
}

"#;

const HELPERS: &str = r#"  function clearState() {
    // Uncached buffers must not remain reachable through the module state.
    spans = kinds = nodeFlags = payloadBuffer = payload = extraBuffer = extra = pool = undefined;
    activeLazyAst = null;
    patchSelfId = -1;
  }

  function encLiteralNode(n) {
    if (n.regex != null || n.value instanceof RegExp) return encRegExpLiteral(n);
    if (n.bigint != null || typeof n.value === "bigint") return encBigIntLiteral(n);
    if (typeof n.value === "string") return encStringLiteral(n);
    if (typeof n.value === "number") return encNumericLiteral(n);
    if (typeof n.value === "boolean") return encBooleanLiteral(n);
    return encNullLiteral(n);
  }

  function enumValue(enumIndex, value) {
    const index = ENUMS[enumIndex]?.indexOf(value);
    return index == null || index < 0 ? 0 : index;
  }

  function ensureNodes() {
    if (nodeCount - nodeBase < nodeCapacity) return;
    nodeCapacity *= 2;
    const nextSpans = new Uint32Array(nodeCapacity * 2);
    nextSpans.set(spans); spans = nextSpans;
    const nextKinds = new Uint8Array(nodeCapacity);
    nextKinds.set(kinds); kinds = nextKinds;
    const nextNodeFlags = new Uint8Array(nodeCapacity);
    nextNodeFlags.set(nodeFlags); nodeFlags = nextNodeFlags;
    const nextPayload = new ArrayBuffer(nodeCapacity * 8);
    new Uint8Array(nextPayload).set(new Uint8Array(payloadBuffer));
    payloadBuffer = nextPayload; payload = new DataView(payloadBuffer);
  }
  function allocNode(kind, start, end) {
    ensureNodes();
    const index = nodeCount++;
    const slot = index - nodeBase;
    spans[slot * 2] = start >>> 0;
    spans[slot * 2 + 1] = end >>> 0;
    kinds[slot] = kind;
    nodeFlags[slot] = 0;
    return index;
  }
  function allocExtra(count) {
    const start = extraCount;
    extraCount += count;
    const localEnd = extraCount - extraBase;
    if (localEnd > extraCapacity) {
      do extraCapacity *= 2; while (localEnd > extraCapacity);
      const next = new ArrayBuffer(extraCapacity * 4);
      new Uint8Array(next).set(new Uint8Array(extraBuffer));
      extraBuffer = next; extra = new DataView(extraBuffer);
    }
    return start;
  }
  function setPayloadU8(i, o, v) { payload.setUint8((i - nodeBase) * 8 + o, v); }
  function setPayloadI8(i, o, v) { payload.setInt8((i - nodeBase) * 8 + o, v); }
  function setPayloadU16(i, o, v) { payload.setUint16((i - nodeBase) * 8 + o, v, true); }
  function setPayloadI16(i, o, v) { payload.setInt16((i - nodeBase) * 8 + o, v, true); }
  function setPayloadU32(i, o, v) { payload.setUint32((i - nodeBase) * 8 + o, v, true); }
  function setPayloadI32(i, o, v) { payload.setInt32((i - nodeBase) * 8 + o, v, true); }
  function setPayloadF64(i, o, v) { payload.setFloat64((i - nodeBase) * 8 + o, v, true); }
  function setExtraU8(i, o, v) { extra.setUint8((i - extraBase) * 4 + o, v); }
  function setExtraI8(i, o, v) { extra.setInt8((i - extraBase) * 4 + o, v); }
  function setExtraU16(i, o, v) { extra.setUint16((i - extraBase) * 4 + o, v, true); }
  function setExtraI16(i, o, v) { extra.setInt16((i - extraBase) * 4 + o, v, true); }
  function setExtraU32(i, o, v) { extra.setUint32((i - extraBase) * 4 + o, v, true); }
  function setExtraI32(i, o, v) { extra.setInt32((i - extraBase) * 4 + o, v, true); }
  function setExtraF64(i, o, v) { extra.setFloat64((i - extraBase) * 4 + o, v, true); }

  function encArray(values, encoder, holes) {
    const length = values?.length ?? 0;
    if (!length) return 0;
    // Reserve the contiguous range before children allocate their own extra data.
    const start = allocExtra(length);
    for (let index = 0; index < length; index++) {
      const value = values[index];
      const id = holes && value == null ? NULL : encoder(value);
      // A child may grow extraBuffer, so use the current DataView.
      setExtraU32(start + index, 0, id);
    }
    return start;
  }

  function encArraySlice(values, encoder, from, end) {
    if (from === end) return 0;
    const start = allocExtra(end - from);
    for (let index = from, slot = start; index < end; index++, slot++) {
      const id = encoder(values[index]);
      setExtraU32(slot, 0, id);
    }
    return start;
  }

  function encTemplateElements(values, templateStart) {
    const length = values?.length ?? 0;
    if (!length) return 0;
    const start = allocExtra(length);
    const delimited = values[0].start === templateStart;
    for (let index = 0; index < length; index++) {
      const id = encTemplateElement(values[index], delimited);
      setExtraU32(start + index, 0, id);
    }
    return start;
  }

  function writeArrayRange(start, values, view, offset) {
    // Called after the parent is allocated, so view refers to the current buffer.
    view.setUint32(offset, start, true);
    view.setUint32(offset + 4, start + (values?.length ?? 0), true);
  }

  function writeRange(start, length, view, offset) {
    view.setUint32(offset, start, true);
    view.setUint32(offset + 4, start + length, true);
  }

  function encStr(value, view, offset, wtf8) {
    if (typeof value === "string") {
      const length = value.length;
      const start = poolLength;
      const localStart = start - poolBase;
      const end = start + length;
      // Keep the short ASCII path small enough to inline into field encoders.
      if (length > 0 && length <= 64 && localStart + length <= pool.length && end <= 0x7fffffff) {
        let index = 0;
        for (; index < length; index++) {
          const code = value.charCodeAt(index);
          if (code >= 0x80) break;
          pool[localStart + index] = code;
        }
        if (index === length) {
          poolLength = end;
          view.setUint32(offset, start, true);
          view.setUint32(offset + 4, end, true);
          return;
        }
      }
    }
    encStrSlow(value, view, offset, wtf8);
  }

  function encStrSlow(value, view, offset, wtf8 = false) {
    if (value == null || value === "") {
      view.setUint32(offset, 0, true);
      view.setUint32(offset + 4, 0, true);
      return;
    }
    if (typeof value !== "string") value = String(value);
    const start = poolLength;
    const localStart = start - poolBase;
    const length = value.length;
    ensurePool(length * 3);
    const useWtf8 = wtf8 && !isWellFormed(value);
    const written = useWtf8
      ? writeWtf8(value, localStart)
      : writeUtf8.call(pool, value, localStart, poolCapacity - localStart, "utf8");
    hasWtf8 ||= useWtf8;
    poolLength += written;
    if (firstNonAsciiPos === NULL && written !== length) {
      let index = 0;
      while (value.charCodeAt(index) < 0x80) index++;
      firstNonAsciiPos = start + index;
    }
    view.setUint32(offset, start, true);
    view.setUint32(offset + 4, poolLength, true);
  }

  function writeWtf8(value, start) {
    let offset = start;
    for (let index = 0; index < value.length; index++) {
      let code = value.charCodeAt(index);
      if (code < 0x80) {
        pool[offset++] = code;
      } else if (code < 0x800) {
        pool[offset++] = 0xc0 | (code >> 6);
        pool[offset++] = 0x80 | (code & 0x3f);
      } else {
        if (code >= 0xd800 && code <= 0xdbff) {
          const next = value.charCodeAt(index + 1);
          if (next >= 0xdc00 && next <= 0xdfff) {
            code = 0x10000 + ((code - 0xd800) << 10) + next - 0xdc00;
            index++;
            pool[offset++] = 0xf0 | (code >> 18);
            pool[offset++] = 0x80 | ((code >> 12) & 0x3f);
            pool[offset++] = 0x80 | ((code >> 6) & 0x3f);
            pool[offset++] = 0x80 | (code & 0x3f);
            continue;
          }
        }
        pool[offset++] = 0xe0 | (code >> 12);
        pool[offset++] = 0x80 | ((code >> 6) & 0x3f);
        pool[offset++] = 0x80 | (code & 0x3f);
      }
    }
    return offset - start;
  }

  function ensurePool(additionalBytes) {
    if (poolLength + additionalBytes > 0x7fffffff) throw new RangeError("AST string source exceeds signed 32-bit range");
    const localUsed = poolLength - poolBase;
    const required = localUsed + additionalBytes;
    if (required <= poolCapacity) return;
    do poolCapacity *= 2; while (required > poolCapacity);
    const next = new Uint8Array(poolCapacity);
    next.set(pool.subarray(0, localUsed)); pool = next;
  }

  function templateRaw(raw) {
    return raw.includes("\r") ? raw.replace(/\r\n?/g, "\n") : raw;
  }

  function numericKind(raw) {
    if (typeof raw !== "string" || raw.length < 2 || raw.charCodeAt(0) !== 48) return "decimal";
    const prefix = raw[1].toLowerCase();
    return prefix === "x" ? "hex" : prefix === "o" || /^0[0-7]+$/.test(raw) ? "octal" : prefix === "b" ? "binary" : "decimal";
  }
  function numericRaw(node) {
    if (typeof node.raw !== "string") return null;
    const normalized = node.raw.includes("_") ? node.raw.replaceAll("_", "") : node.raw;
    const kind = numericKind(normalized);
    const value = kind === "octal" && normalized[1]?.toLowerCase() !== "o"
      ? parseInt(normalized.slice(1), 8)
      : +normalized;
    return Object.is(value, node.value) ? node.raw : null;
  }

  function bigIntValue(node) {
    return typeof node.value === "bigint" ? node.value : BigInt(node.bigint ?? 0);
  }

  function bigIntRaw(node) {
    const value = bigIntValue(node);
    if (typeof node.raw === "string" && node.raw.endsWith("n")) {
      const raw = node.raw.slice(0, -1);
      try {
        if (BigInt(raw.replaceAll("_", "")) === value) return raw;
      } catch {}
    }
    return String(value);
  }

  function propertyKeyNode(node) {
    if (node?.type !== "Literal" ||
        (node.bigint == null && typeof node.value !== "bigint") ||
        bigIntValue(node) >= 0n) return node;
    return { type: "Literal", start: node.start, end: node.end, value: String(bigIntValue(node)), bigint: null, raw: "" };
  }

  function hexDigit(code) {
    if (code >= 0x30 && code <= 0x39) return code - 0x30;
    if (code >= 0x41 && code <= 0x46) return code - 0x41 + 10;
    if (code >= 0x61 && code <= 0x66) return code - 0x61 + 10;
    return -1;
  }

  function directiveRawValue(raw, unescaped) {
    // The caller already matched the raw interior to this existing string.
    if (raw.indexOf("\\", 1) === -1) return unescaped;
    let result = "";
    for (let index = 1; index < raw.length - 1; index++) {
      let code = raw.charCodeAt(index);
      if (code !== 0x5c) {
        result += raw[index];
        continue;
      }
      if (++index >= raw.length - 1) return null;
      code = raw.charCodeAt(index);
      if (code === 0x0a || code === 0x2028 || code === 0x2029) continue;
      if (code === 0x0d) {
        if (raw.charCodeAt(index + 1) === 0x0a) index++;
        continue;
      }
      const escaped = { 0x62: 0x08, 0x66: 0x0c, 0x6e: 0x0a,
        0x72: 0x0d, 0x74: 0x09, 0x76: 0x0b }[code];
      if (escaped !== undefined) {
        result += String.fromCharCode(escaped);
        continue;
      }
      if (code === 0x78 || code === 0x75) {
        let digits = code === 0x78 ? 2 : 4;
        let start = index + 1;
        let end = start + digits;
        if (code === 0x75 && raw.charCodeAt(start) === 0x7b) {
          start++;
          end = raw.indexOf("}", start);
          if (end < 0 || end === start) return null;
        }
        let value = 0;
        for (let cursor = start; cursor < end; cursor++) {
          const digit = hexDigit(raw.charCodeAt(cursor));
          if (digit < 0) return null;
          value = value * 16 + digit;
        }
        if (end > raw.length - 1 || value > 0x10ffff) return null;
        result += code === 0x75 && raw.charCodeAt(index + 1) === 0x7b
          ? String.fromCodePoint(value)
          : String.fromCharCode(value);
        index = code === 0x75 && raw.charCodeAt(index + 1) === 0x7b ? end : end - 1;
        continue;
      }
      if (code >= 0x30 && code <= 0x37) {
        let value = code - 0x30;
        const maxDigits = code <= 0x33 ? 3 : 2;
        let digits = 1;
        while (digits < maxDigits) {
          const next = raw.charCodeAt(index + 1);
          if (next < 0x30 || next > 0x37) break;
          value = value * 8 + next - 0x30;
          index++;
          digits++;
        }
        result += String.fromCharCode(value);
        continue;
      }
      result += raw[index];
    }
    return result;
  }

  function jsxStringRaw(node) {
    const raw = node.raw;
    if (typeof raw !== "string" || raw.length < 2) return "";
    const quote = raw[0];
    return (quote === "\"" || quote === "'") &&
      raw[raw.length - 1] === quote && raw.slice(1, -1) === node.value
      ? raw
      : "";
  }

  function escapeJsxText(value) {
    return value.replace(/[&<>{}]/g, (ch) => {
      switch (ch) {
        case "&": return "&amp;";
        case "<": return "&lt;";
        case ">": return "&gt;";
        case "{": return "&#123;";
        case "}": return "&#125;";
        default: return ch;
      }
    });
  }

  function jsxTextValue(node) {
    const value = node.value;
    const raw = node.raw;
    if (typeof value !== "string") return typeof raw === "string" ? raw : "";
    if (typeof raw === "string" && (raw === value || raw.includes("&"))) {
      return raw;
    }
    return escapeJsxText(value);
  }

"#;

const ENCODE_START: &str = r#"
function encode(program) {
  try {
    return _encode(program);
  } finally {
    clearState();
  }
}

function _encode(program) {
  const lazyState = program !== null && typeof program === "object" ? program[LAZY_NODE] : undefined;
  if (lazyState !== undefined && lazyState._id === lazyState._ast.programIndex) {
    return _encodeLazy(program, lazyState._ast);
  }
  const sizeHint = program.end || 0;
  const buffers = reusableBuffers ?? createBuffers(sizeHint);
  reusableBuffers = undefined;
  ({
    nodeCapacity, spans, kinds, nodeFlags, payloadBuffer, payload,
    extraCapacity, extraBuffer, extra, poolCapacity, pool,
  } = buffers);
  nodeBase = extraBase = poolBase = 0;
  nodeCount = extraCount = poolLength = 0;
  hasWtf8 = false;
  isTs = 0;
  firstNonAsciiPos = NULL;

  // Fields and padding not explicitly written by a node must remain zero.
  new Uint8Array(payloadBuffer).fill(0, 0, buffers.nodeCount * 8);
  new Uint8Array(extraBuffer).fill(0, 0, buffers.extraCount * 4);
"#;

const POSTAMBLE: &str = r#"  const root = encProgram(program);
  const header = buffers.header;
  const view = new DataView(header.buffer);

  view.setUint32(0, nodeCount, true);
  view.setUint32(4, extraCount, true);
  // A source section must be valid UTF-8. Move strings containing lone
  // surrogates into the extra WTF-8 pool without changing any string offset.
  view.setUint32(8, hasWtf8 ? poolLength : 0, true);
  view.setUint32(12, hasWtf8 ? 0 : poolLength, true);
  view.setUint32(16, 0, true);
  view.setUint32(20, 0, true);
  view.setUint32(24, 0, true);
  view.setUint32(28, root, true);
  const sourceType = enumValue("SourceType", program.sourceType);
  view.setUint32(32, sourceType | ((isTs !== 0) << 2), true);
  view.setUint32(36, hasWtf8 ? 0 : firstNonAsciiPos === NULL ? poolLength : firstNonAsciiPos, true);

  let spanBytes = new Uint8Array(spans.buffer, 0, nodeCount * 8);
  if (!NATIVE_LITTLE_ENDIAN) {
    spanBytes = new Uint8Array(nodeCount * 8);
    const spanView = new DataView(spanBytes.buffer);
    for (let index = 0; index < nodeCount * 2; index++) {
      spanView.setUint32(index * 4, spans[index], true);
    }
  }
  const parts = [
    header,
    spanBytes,
    kinds.subarray(0, nodeCount),
    nodeFlags.subarray(0, nodeCount),
    new Uint8Array(payloadBuffer, 0, nodeCount * 8),
    new Uint8Array(extraBuffer, 0, extraCount * 4),
    pool.subarray(0, poolLength),
  ];
  const bufferCapacityBytes = spans.byteLength + kinds.byteLength + nodeFlags.byteLength +
    payloadBuffer.byteLength + extraBuffer.byteLength + pool.byteLength;
  if (bufferCapacityBytes <= MAX_ENCODER_CACHE_BYTES) {
    Object.assign(buffers, {
      nodeCapacity, spans, kinds, nodeFlags, payloadBuffer, payload, nodeCount,
      extraCapacity, extraBuffer, extra, extraCount, poolCapacity, pool,
    });
    reusableBuffers = buffers;
  }
  return parts;
}

export { encode };
"#;
