use std::{
    collections::{HashMap, HashSet},
    fmt::Write,
    fs,
};

use convert_case::{Case, Casing};
use syn::{Expr, Item, Lit};

use crate::{
    output::RawOutput,
    schema::{AstStruct, AstType, FieldLocation, Schema, TypeId},
};

use super::estree::ENUMS;

const OUTPUT_DIR: &str = "packages/protocol/ast";
const JSX_ENTITIES_SOURCE: &str = "crates/swc_ecma_ast/src/syntax.rs";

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
    let jsx_entities = jsx_entities();
    let mut outputs = vec![RawOutput {
        path: format!("{OUTPUT_DIR}/encode-runtime.js"),
        content: ENCODE_RUNTIME
            .replace("__JSX_ENTITIES__", &jsx_entities)
            .into_bytes(),
    }];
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
    let mut output = PREAMBLE.replace("__ENUMS__", &enums).replace(
        "__TS_STATE__",
        if is_ts {
            "\nlet bindingEndsIndex, bindingEndsData;"
        } else {
            ""
        },
    );
    output.push_str("const CTX_ASSIGNMENT = 1 << 0;\n");
    if is_ts {
        output.push_str("const CTX_NAMESPACE = 1 << 1;\nconst CTX_IMPORT_TYPE = 1 << 2;\n");
    }
    let mut helpers = HELPERS
        .replace(
            "__TS_CLEAR_STATE__",
            if is_ts {
                "\n    bindingEndsIndex = bindingEndsData = undefined;"
            } else {
                ""
            },
        )
        .replace(
            "__TS_BINDING_END_HELPER__",
            if is_ts {
                "\n  function bindingEnd(node) {\n    if (bindingEndsIndex === undefined) return node.end;\n    // Respect explicit range edits made by a plugin.\n    const slot = bindingEndsIndex.get(node.start);\n    return slot !== undefined && bindingEndsData[slot] === node.end\n      ? bindingEndsData[slot + 1]\n      : node.end;\n  }\n\n"
            } else {
                ""
            },
        );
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
    for line in helpers.lines() {
        writeln!(output, "{}", line.strip_prefix("  ").unwrap_or(line)).unwrap();
    }
    output.push_str(
        &ENCODE_START
            .replace("function encode(", &format!("function {name}("))
            .replace(
                "__TS_LOAD_BINDING_ENDS__",
                if is_ts {
                    "  const bindingEndMeta = metadata?.bindingEnds;\n  bindingEndsIndex = bindingEndMeta?.index;\n  bindingEndsData = bindingEndMeta?.data;\n"
                } else {
                    ""
                },
            ),
    );
    output.push_str(&POSTAMBLE.replace("export { encode };", &format!("export {{ {name} }};")));
    // Assign indices from the same table used to emit the enum arrays.
    for (index, (name, _)) in encoder_enums.iter().enumerate() {
        output = output.replace(
            &format!("enumValue(\"{name}\","),
            &format!("enumValue({index},"),
        );
    }
    output
}

/// Emits the parser's `XHTML_ENTITIES` table from `swc_next_ecma_ast::jsx` so
/// the encoder decodes JSX text with the same character references.
fn jsx_entities() -> String {
    let content = fs::read_to_string(JSX_ENTITIES_SOURCE)
        .unwrap_or_else(|_| panic!("Cannot find {JSX_ENTITIES_SOURCE}"));
    let file = syn::parse_file(&content)
        .unwrap_or_else(|error| panic!("cannot parse {JSX_ENTITIES_SOURCE}: {error}"));
    let table = file
        .items
        .iter()
        .find_map(|item| match item {
            Item::Mod(module) if module.ident == "jsx" => module.content.as_ref(),
            _ => None,
        })
        .and_then(|(_, items)| {
            items.iter().find_map(|item| match item {
                Item::Const(item) if item.ident == "XHTML_ENTITIES" => Some(&*item.expr),
                _ => None,
            })
        });
    let Some(Expr::Reference(table)) = table else {
        panic!("XHTML_ENTITIES not found in {JSX_ENTITIES_SOURCE}");
    };
    let Expr::Array(table) = &*table.expr else {
        panic!("XHTML_ENTITIES must be an array literal");
    };

    let mut output = String::from("const JSX_ENTITIES = {\n  __proto__: null,");
    for (index, entry) in table.elems.iter().enumerate() {
        let Expr::Tuple(entry) = entry else {
            panic!("XHTML_ENTITIES entries must be tuples");
        };
        let mut fields = entry.elems.iter();
        let (Some(Expr::Lit(name)), Some(Expr::Lit(value)), None) =
            (fields.next(), fields.next(), fields.next())
        else {
            panic!("XHTML_ENTITIES entries must be (&str, u16) literals");
        };
        let (Lit::Str(name), Lit::Int(value)) = (&name.lit, &value.lit) else {
            panic!("XHTML_ENTITIES entries must be (&str, u16) literals");
        };
        let value: u16 = value.base10_parse().unwrap();
        output.push_str(if index % 8 == 0 { "\n  " } else { " " });
        write!(output, "{}: 0x{value:04X},", name.value()).unwrap();
    }
    output.push_str("\n};\n");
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
        "TsQualifiedName" | "ArrayPattern" | "ObjectPattern" | "AssignmentPattern"
        | "BindingRestElement" | "BindingProperty" => "n, context = 0",
        _ => "n",
    };
    writeln!(output, "  function enc{name}({parameters}) {{").unwrap();
    if name.starts_with("Ts") {
        output.push_str("    isTs = 1;\n");
    }
    write_special_prelude(output, name, dispatch.is_ts);

    let layout = &ast.layout;
    let mut fields = Vec::with_capacity(ast.fields.len());
    let mut ts_flags = Vec::new();

    for (field_index, field) in ast.fields.iter().enumerate() {
        let is_pure_call =
            matches!(name.as_str(), "CallExpression" | "NewExpression") && field.name == "pure";
        if field.attrs.estree_skip
            && !is_pure_call
            && matches!(layout.fields[field_index], FieldLocation::Flags { .. })
        {
            continue;
        }
        let ty = &schema.types[field.type_id];
        let ts_field = is_ts_field(name, &field.name, ty, schema);
        let source = field_source(name, &field.name);
        let source = if !dispatch.is_ts && name == "PropertyDefinition" && field.name == "accessor"
        {
            "n.type === \"AccessorProperty\"".into()
        } else if is_pure_call {
            "pureCallSet !== undefined && pureCallSet.has(n)".into()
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
            field.name.as_str(),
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

    let value = |name: &str| {
        &fields
            .iter()
            .find(|(field_name, ..)| *field_name == name)
            .unwrap()
            .2
    };
    if name == "FormalParameter" && dispatch.is_ts {
        writeln!(
            output,
            "    if ({optional} && {annotation} === NULL && {initializer} !== NULL) {{\n      const span = {pattern} * 2;\n      // Undo the decoder's optional-marker extension when round-trip metadata\n      // did not already restore the pattern's original end.\n      if (spans[span + 1] === (_pattern.end >>> 0)) {{\n        spans[span + 1] -= spans[span + 1] > spans[span];\n      }}\n    }}",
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
    let (start, end) = span_expression(name, dispatch.is_ts);
    writeln!(
        output,
        "    const index = allocNode({kind}, {start}, {end});"
    )
    .unwrap();
    if name == "TemplateElement" {
        writeln!(
            output,
            "    if (delimited) {{\n      const span = index * 2;\n      const endOffset = 2 - {tail};\n      // TS ESTree spans include delimiters; wire spans cover only raw content.\n      const trim = spans[span + 1] - spans[span] > endOffset;\n      spans[span] += trim;\n      spans[span + 1] -= endOffset * trim;\n    }}",
            tail = value("tail"),
        )
        .unwrap();
    }
    if let Some(offset) = layout.extra_start_offset() {
        writeln!(output, "    setPayloadU32(index, {offset}, extraId);").unwrap();
    }
    for (_, ty, local, source, length, location) in fields {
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
                format!("nodeFlags[index] |= ({component}) & {mask};")
            } else {
                format!("nodeFlags[index] |= (({component}) & {mask}) << {shift};")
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
        FieldLocation::Payload { offset, .. } => format!("payload, index * 8 + {offset}"),
        FieldLocation::Extra { index } => format!("extra, (extraId + {index}) * 4"),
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
        ("TsQualifiedName", "left")
        | ("ArrayPattern" | "ObjectPattern", "rest")
        | ("AssignmentPattern", "left")
        | ("BindingRestElement", "argument")
        | ("BindingProperty", "value") => format!("{encoder}({source}, context)"),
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

fn span_expression(node: &str, is_ts: bool) -> (&'static str, &'static str) {
    if node == "FormalParameters" {
        ("_start", "_end")
    } else if is_ts && node == "FormalParameter" {
        ("_start", "n.end")
    } else if is_ts && matches!(node, "BindingIdentifier" | "ObjectPattern" | "ArrayPattern") {
        ("n.start", "bindingEnd(n)")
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
        : { ...n.expression, raw: "" };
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
        argument: { ...n, value: absolute, bigint: String(absolute), raw: null },
      });
    }
"#,
        ),
        "FormalParameter" if is_ts => output.push_str(
            r#"    const _hasInitializer = n.type === "AssignmentPattern";
    const _pattern = _hasInitializer ? n.left : n;
    const _initializer = _hasInitializer ? n.right : null;
    const _firstDecorator = n.decorators?.[0];
    const _start =
      _firstDecorator != null &&
      _firstDecorator.start < _firstDecorator.end &&
      _firstDecorator.start < n.start
        ? _firstDecorator.start
        : n.start;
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
            write_rest_array_prelude(output, "n", "from", "encFormalParameterItem", true, false)
        }
        "ArrayPattern" => write_array_pattern_prelude(output),
        "ObjectPattern" => write_rest_array_prelude(
            output,
            "n.properties",
            "0",
            "encBindingProperty",
            false,
            true,
        ),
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
      const id = value == null ? NULL : encBindingPattern(value, context);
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
    pass_context: bool,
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
            "    const _savedSpan = paramSpans?.get(n);\n    const _start = _savedSpan !== undefined ? _savedSpan[0] : (paramSpans !== undefined ? 0 : (_length > {from} ? _values[{from}].start : 0));"
        )
        .unwrap();
        writeln!(
            output,
            "    const _end = _savedSpan !== undefined ? _savedSpan[1] : (paramSpans !== undefined ? 0 : (_length > {from} ? _values[_length - 1].end : 0));"
        )
        .unwrap();
    }
    output.push_str("    const _itemsStart = _itemCount ? allocExtra(_itemCount) : 0;\n    let slot = _itemsStart;\n");
    writeln!(output, "    for (let i = {from}; i < _length; i++) {{").unwrap();
    output.push_str(
        "      const value = _values[i];\n      if (value?.type !== \"RestElement\") {\n",
    );
    if pass_context {
        writeln!(output, "        const id = {encoder}(value, context);").unwrap();
    } else {
        writeln!(output, "        const id = {encoder}(value);").unwrap();
    }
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
        let params = if matches!(name.as_str(), "BindingPattern" | "TsQualifiedNameLeft") {
            "n, context = 0"
        } else {
            "n"
        };
        writeln!(output, "  function enc{name}({params}) {{").unwrap();
        if name == "JsxAttributeValue" {
            output.push_str("    if (n.type === \"Literal\" && typeof n.value === \"string\") return encStringLiteral({ ...n, raw: jsxStringRaw(n) });\n");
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
                write_dispatch(output, name, estree, &current.direct.groups[estree]);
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

fn write_dispatch(output: &mut String, enum_name: &str, estree: &str, candidates: &[String]) {
    if enum_name == "BindingPattern" {
        match estree {
            "Identifier" => {
                output.push_str("        return (context & CTX_ASSIGNMENT) ? encIdentifierReference(n) : encBindingIdentifier(n);\n");
                return;
            }
            "ArrayPattern" | "ObjectPattern" | "AssignmentPattern" => {
                writeln!(output, "        return enc{estree}(n, context);").unwrap();
                return;
            }
            "RestElement" => {
                output.push_str("        return encBindingRestElement(n, context);\n");
                return;
            }
            _ => {}
        }
    }
    if enum_name == "AssignmentTarget" && matches!(estree, "ArrayPattern" | "ObjectPattern") {
        writeln!(output, "        return enc{estree}(n, CTX_ASSIGNMENT);").unwrap();
        return;
    }
    if enum_name == "TsQualifiedNameLeft" && estree == "Identifier" {
        output.push_str("        if (context & CTX_NAMESPACE) return encBindingIdentifier(n);\n");
        output.push_str("        if (context & CTX_IMPORT_TYPE) return encIdentifierName(n);\n");
        output.push_str("        return encIdentifierReference(n);\n");
        return;
    }
    if estree == "TSQualifiedName" {
        let context = match enum_name {
            "TsModuleName" => Some("CTX_NAMESPACE"),
            "TsImportTypeQualifier" => Some("CTX_IMPORT_TYPE"),
            "TsQualifiedNameLeft" => Some("context"),
            _ => None,
        };
        if let Some(context) = context {
            writeln!(output, "        return encTsQualifiedName(n, {context});").unwrap();
            return;
        }
    }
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

const ENCODE_RUNTIME: &str = r#"// generated by tasks/ast_tools, do not edit

export const writeUtf8 = (() => {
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
export const NATIVE_LITTLE_ENDIAN =
  new Uint8Array(new Uint32Array([1]).buffer)[0] === 1;
export const isWellFormed = String.prototype.isWellFormed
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

__JSX_ENTITIES__
export function templateRaw(raw) {
  return raw.includes("\r") ? raw.replace(/\r\n?/g, "\n") : raw;
}

function numericKind(raw) {
  if (typeof raw !== "string" || raw.length < 2 || raw.charCodeAt(0) !== 48) return "decimal";
  const prefix = raw[1].toLowerCase();
  return prefix === "x" ? "hex" : prefix === "o" || /^0[0-7]+$/.test(raw) ? "octal" : prefix === "b" ? "binary" : "decimal";
}

export function numericRaw(node) {
  if (typeof node.raw !== "string") return null;
  const normalized = node.raw.includes("_") ? node.raw.replaceAll("_", "") : node.raw;
  const kind = numericKind(normalized);
  const value = kind === "octal" && normalized[1]?.toLowerCase() !== "o"
    ? parseInt(normalized.slice(1), 8)
    : +normalized;
  return Object.is(value, node.value) ? node.raw : null;
}

export function bigIntValue(node) {
  return typeof node.value === "bigint" ? node.value : BigInt(node.bigint ?? 0);
}

export function bigIntRaw(node) {
  const value = bigIntValue(node);
  if (typeof node.raw === "string" && node.raw.endsWith("n")) {
    const raw = node.raw.slice(0, -1);
    try {
      if (BigInt(raw.replaceAll("_", "")) === value) return raw;
    } catch {}
  }
  return String(value);
}

export function propertyKeyNode(node) {
  if (node?.type !== "Literal" ||
      (node.bigint == null && typeof node.value !== "bigint") ||
      bigIntValue(node) >= 0n) return node;
  return { ...node, value: String(bigIntValue(node)), bigint: null, raw: "" };
}

function hexDigit(code) {
  if (code >= 0x30 && code <= 0x39) return code - 0x30;
  if (code >= 0x41 && code <= 0x46) return code - 0x41 + 10;
  if (code >= 0x61 && code <= 0x66) return code - 0x61 + 10;
  return -1;
}

export function directiveRawValue(raw, unescaped) {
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

export function jsxStringRaw(node) {
  const raw = node.raw;
  if (typeof raw !== "string" || raw.length < 2) return "";
  const quote = raw[0];
  if ((quote !== "\"" && quote !== "'") || raw[raw.length - 1] !== quote) return "";
  const inner = raw.slice(1, -1);
  return inner === node.value || decodeJsxEntities(inner, true) === node.value ? raw : "";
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

// Decodes character references like `decode_jsx_entities_utf8` /
// `decode_jsx_entities_wtf8` in `swc_next_ecma_ast::jsx`.
function decodeJsxEntities(raw, allowSurrogates) {
  let result = "";
  let last = 0;
  for (let amp = raw.indexOf("&"); amp >= 0; amp = raw.indexOf("&", amp + 1)) {
    let end = amp + 1;
    let code = -1;
    if (raw.charCodeAt(end) === 0x23) {
      const hex = raw.charCodeAt(++end) === 0x78;
      if (hex) end++;
      const digits = end;
      let value = 0;
      for (; end < raw.length && value <= 0x10ffff; end++) {
        const ch = raw.charCodeAt(end);
        const digit = hex ? hexDigit(ch) : ch >= 0x30 && ch <= 0x39 ? ch - 0x30 : -1;
        if (digit < 0) break;
        value = value * (hex ? 16 : 10) + digit;
      }
      if (end > digits && raw.charCodeAt(end) === 0x3b && value <= 0x10ffff) code = value;
    } else {
      while (end < raw.length) {
        const ch = raw.charCodeAt(end);
        if (
          (ch >= 0x30 && ch <= 0x39) ||
          (ch >= 0x41 && ch <= 0x5a) ||
          (ch >= 0x61 && ch <= 0x7a)
        ) {
          end++;
        } else {
          break;
        }
      }
      if (raw.charCodeAt(end) === 0x3b) code = JSX_ENTITIES[raw.slice(amp + 1, end)] ?? -1;
    }
    if (code < 0 || (!allowSurrogates && code >= 0xd800 && code <= 0xdfff)) continue;
    result += raw.slice(last, amp) + String.fromCodePoint(code);
    last = end + 1;
    amp = end;
  }
  return last === 0 ? raw : result + raw.slice(last);
}

export function jsxTextValue(node) {
  const value = node.value;
  const raw = node.raw;
  if (typeof value !== "string") return typeof raw === "string" ? raw : "";
  if (typeof raw === "string" && (raw === value || decodeJsxEntities(raw, false) === value)) {
    return raw;
  }
  return escapeJsxText(value);
}
"#;

const PREAMBLE: &str = r#"// generated by tasks/ast_tools, do not edit

import {
  NATIVE_LITTLE_ENDIAN,
  bigIntRaw,
  bigIntValue,
  directiveRawValue,
  isWellFormed,
  jsxStringRaw,
  jsxTextValue,
  numericRaw,
  propertyKeyNode,
  templateRaw,
  writeUtf8,
} from "./encode-runtime.js";

const NULL = 0xffffffff;
const HEADER_SIZE = 40;

__ENUMS__
// Maximum combined capacity of the reusable data buffers.
const MAX_ENCODER_CACHE_BYTES = 32 * 1024 * 1024;
let reusableBuffers;
let nodeCapacity, spans, kinds, nodeFlags, payloadBuffer, payload;
let extraCapacity, extraBuffer, extra, poolCapacity, pool;
let nodeCount = 0, extraCount = 0, poolLength = 0;
let hasWtf8 = false, firstNonAsciiPos = NULL, isTs = 0;
let baseOffset = 0, hasExternalSource = false, asciiSource, paramSpans, pureCallSet;__TS_STATE__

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
    paramSpans = pureCallSet = asciiSource = undefined;__TS_CLEAR_STATE__
    baseOffset = 0;
    hasExternalSource = false;
  }

  function enumValue(enumIndex, value) {
    const index = ENUMS[enumIndex]?.indexOf(value);
    return index == null || index < 0 ? 0 : index;
  }

  function ensureNodes() {
    if (nodeCount < nodeCapacity) return;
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
__TS_BINDING_END_HELPER__  function allocNode(kind, start, end) {
    ensureNodes();
    const index = nodeCount++;
    spans[index * 2] = start >>> 0;
    spans[index * 2 + 1] = end >>> 0;
    kinds[index] = kind;
    nodeFlags[index] = 0;
    return index;
  }
  function allocExtra(count) {
    const start = extraCount;
    extraCount += count;
    if (extraCount > extraCapacity) {
      do extraCapacity *= 2; while (extraCount > extraCapacity);
      const next = new ArrayBuffer(extraCapacity * 4);
      new Uint8Array(next).set(new Uint8Array(extraBuffer));
      extraBuffer = next; extra = new DataView(extraBuffer);
    }
    return start;
  }
  function setPayloadU8(i, o, v) { payload.setUint8(i * 8 + o, v); }
  function setPayloadI8(i, o, v) { payload.setInt8(i * 8 + o, v); }
  function setPayloadU16(i, o, v) { payload.setUint16(i * 8 + o, v, true); }
  function setPayloadI16(i, o, v) { payload.setInt16(i * 8 + o, v, true); }
  function setPayloadU32(i, o, v) { payload.setUint32(i * 8 + o, v, true); }
  function setPayloadI32(i, o, v) { payload.setInt32(i * 8 + o, v, true); }
  function setPayloadF64(i, o, v) { payload.setFloat64(i * 8 + o, v, true); }
  function setExtraU8(i, o, v) { extra.setUint8(i * 4 + o, v); }
  function setExtraI8(i, o, v) { extra.setInt8(i * 4 + o, v); }
  function setExtraU16(i, o, v) { extra.setUint16(i * 4 + o, v, true); }
  function setExtraI16(i, o, v) { extra.setInt16(i * 4 + o, v, true); }
  function setExtraU32(i, o, v) { extra.setUint32(i * 4 + o, v, true); }
  function setExtraI32(i, o, v) { extra.setInt32(i * 4 + o, v, true); }
  function setExtraF64(i, o, v) { extra.setFloat64(i * 4 + o, v, true); }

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

  function encSourceStr(value, view, offset) {
    const spanIdx = (nodeCount - 1) * 2;
    const s = spans[spanIdx];
    const e = spans[spanIdx + 1];
    if (e <= baseOffset) {
      const diff = e - s - value.length;
      if (diff === 0 && asciiSource.startsWith(value, s)) {
        view.setUint32(offset, s, true);
        view.setUint32(offset + 4, e, true);
        return true;
      }
      if (diff === 2 && asciiSource.startsWith(value, s + 1)) {
        view.setUint32(offset, s + 1, true);
        view.setUint32(offset + 4, e - 1, true);
        return true;
      }
      if (diff === 1 && asciiSource.startsWith(value, s + 1)) {
        view.setUint32(offset, s + 1, true);
        view.setUint32(offset + 4, e, true);
        return true;
      }
    }
    return false;
  }

  function encStr(value, view, offset, wtf8) {
    if (typeof value === "string") {
      if (asciiSource !== undefined && encSourceStr(value, view, offset)) return;
      const length = value.length;
      const start = poolLength;
      const end = start + length;
      // Keep the short ASCII path small enough to inline into field encoders.
      if (length > 0 && length <= 64 && end <= pool.length && baseOffset + end <= 0x7fffffff) {
        let index = 0;
        for (; index < length; index++) {
          const code = value.charCodeAt(index);
          if (code >= 0x80) break;
          pool[start + index] = code;
        }
        if (index === length) {
          poolLength = end;
          view.setUint32(offset, baseOffset + start, true);
          view.setUint32(offset + 4, baseOffset + end, true);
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
    const length = value.length;
    ensurePool(length * 3);
    const useWtf8 = wtf8 && !isWellFormed(value);
    const written = useWtf8
      ? writeWtf8(value, start)
      : writeUtf8.call(pool, value, start, poolCapacity - start, "utf8");
    hasWtf8 ||= useWtf8;
    poolLength += written;
    if (firstNonAsciiPos === NULL && written !== length) {
      let index = 0;
      while (value.charCodeAt(index) < 0x80) index++;
      firstNonAsciiPos = start + index;
    }
    view.setUint32(offset, baseOffset + start, true);
    view.setUint32(offset + 4, baseOffset + poolLength, true);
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
    const required = poolLength + additionalBytes;
    if (baseOffset + required > 0x7fffffff) throw new RangeError("AST string source exceeds signed 32-bit range");
    if (required <= poolCapacity) return;
    do poolCapacity *= 2; while (required > poolCapacity);
    const next = new Uint8Array(poolCapacity);
    next.set(pool.subarray(0, poolLength)); pool = next;
  }

"#;

const ENCODE_START: &str = r#"
function encode(program, options) {
  try {
    return _encode(program, options);
  } finally {
    clearState();
  }
}

function _encode(program, options) {
  const sizeHint = program.end || 0;
  const buffers = reusableBuffers ?? createBuffers(sizeHint);
  reusableBuffers = undefined;
  ({
    nodeCapacity, spans, kinds, nodeFlags, payloadBuffer, payload,
    extraCapacity, extraBuffer, extra, poolCapacity, pool,
  } = buffers);
  nodeCount = extraCount = poolLength = 0;
  hasWtf8 = false;
  isTs = 0;
  firstNonAsciiPos = NULL;
  const sourceByteLength = options?.sourceByteLength;
  baseOffset = sourceByteLength ?? 0;
  hasExternalSource = sourceByteLength !== undefined;
  const source = options?.source;
  asciiSource =
    hasExternalSource && typeof source === "string" && source.length === baseOffset
      ? source
      : undefined;
  const metadata = options?.metadata;
  paramSpans = metadata?.parameterSpans;
__TS_LOAD_BINDING_ENDS__  pureCallSet = metadata?.pureCalls;

  // Fields and padding not explicitly written by a node must remain zero.
  new Uint8Array(payloadBuffer).fill(0, 0, buffers.nodeCount * 8);
  new Uint8Array(extraBuffer).fill(0, 0, buffers.extraCount * 4);
"#;

const POSTAMBLE: &str = r#"  const root = encProgram(program);
  const header = buffers.header;
  const view = new DataView(header.buffer);

  view.setUint32(0, nodeCount, true);
  view.setUint32(4, extraCount, true);
  if (hasExternalSource) {
    view.setUint32(8, poolLength, true);
    view.setUint32(12, baseOffset, true);
  } else {
    // A source section must be valid UTF-8. Move strings containing lone
    // surrogates into the extra WTF-8 pool without changing any string offset.
    view.setUint32(8, hasWtf8 ? poolLength : 0, true);
    view.setUint32(12, hasWtf8 ? 0 : poolLength, true);
  }
  view.setUint32(16, 0, true);
  view.setUint32(20, 0, true);
  view.setUint32(24, 0, true);
  view.setUint32(28, root, true);
  const sourceType = enumValue("SourceType", program.sourceType);
  view.setUint32(32, sourceType | ((isTs !== 0) << 2), true);
  view.setUint32(36, hasExternalSource || hasWtf8 ? 0 : firstNonAsciiPos === NULL ? poolLength : firstNonAsciiPos, true);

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
