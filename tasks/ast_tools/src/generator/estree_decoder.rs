use std::fmt::Write;

use crate::{
    output::RawOutput,
    schema::{AstStruct, AstType, FieldLocation, Schema},
};

use super::estree::{ENUMS, estree_field_name, estree_type, is_ts_field, ts_extra_fields};

const OUTPUT_DIR: &str = "packages/protocol/ast";

// The bundle build restores these parentheses after minification so V8 compiles
// the decoders and their dispatchers when the module loads.
const PIFE_START: &str = "/* @swc-next-pife-start */";
const PIFE_END: &str = "/* @swc-next-pife-end */";

// Common JS/JSX node bodies kept in a dense hot dispatcher with an O(1) V8 jump
// table so rare cold AST nodes never deoptimize or bloat the hot loop.
const HOT_JS_NODE_KINDS: &[&str] = &[
    "IdentifierReference",
    "IdentifierName",
    "BindingIdentifier",
    "LabelIdentifier",
    "MemberExpression",
    "CallExpression",
    "ObjectProperty",
    "StringLiteral",
    "VariableDeclarator",
    "VariableDeclaration",
    "ObjectExpression",
    "ExpressionStatement",
    "BinaryExpression",
    "NumericLiteral",
    "ReturnStatement",
    "FunctionBody",
    "BlockStatement",
    "IfStatement",
    "AssignmentExpression",
    "UnaryExpression",
    "ThisExpression",
    "LogicalExpression",
    "ConditionalExpression",
    "ArrayExpression",
    "ParenthesizedExpression",
    "Function",
    "ArrowFunctionExpression",
    "FormalParameter",
    "NewExpression",
    "UpdateExpression",
    "PropertyDefinition",
    "MethodDefinition",
    "TemplateLiteral",
    "TemplateElement",
    "SpreadElement",
    "ChainExpression",
    "BindingProperty",
    "BooleanLiteral",
    "NullLiteral",
    "JsxElement",
    "JsxOpeningElement",
    "JsxClosingElement",
    "JsxIdentifier",
    "JsxAttribute",
    "JsxExpressionContainer",
    "JsxText",
];

// Keep the most frequent TS/TSX bodies in the recursive dispatcher. Less
// frequent bodies get their own type feedback, so V8 can optimize them without
// repeatedly compiling all the object literals in a large switch.
const INLINE_HOT_TS_NODE_KINDS: &[&str] = &[
    "IdentifierReference",
    "IdentifierName",
    "BindingIdentifier",
    "LabelIdentifier",
    "MemberExpression",
    "CallExpression",
    "ObjectProperty",
    "StringLiteral",
    "VariableDeclarator",
    "VariableDeclaration",
    "ObjectExpression",
    "TsTypeAnnotation",
    "ExpressionStatement",
    "BinaryExpression",
    "TsTypeReference",
    "NumericLiteral",
    "JsxIdentifier",
    "ArrayExpression",
    // Tuple, infer and rest nodes can occur in bursts in generic signatures.
    // Keeping their literals in the shared hot function avoids V8 pretenuring
    // entire subtrees when a burst coincides with a young-generation GC.
    "TsTupleType",
    "TsInferType",
    "FormalParameterRest",
    "TsArrayType", // Keep deeply nested array types in a single frame per node.
];

// These also dispatch directly from nodeHot. Together with the inline kinds
// they make the switch dense enough to use raw tags without a remapping load.
const OUTLINED_HOT_TS_NODE_KINDS: &[&str] = &[
    "ArrowFunctionExpression",
    "ImportSpecifier",
    "TsNumberKeyword",
    "TsBooleanKeyword",
    "TsTypeParameter",
    "TsTypeParameterDeclaration",
    "TsTypeAliasDeclaration",
    "TsLiteralType",
    "TsTypeLiteral",
    "TsIntersectionType",
    "TsAsExpression",
    "TsQualifiedName",
    "TsAnyKeyword",
    "TsFunctionType",
    "TsIndexedAccessType",
    "TsInterfaceDeclaration",
    "TsInterfaceBody",
    "TsThisType",
    "TsUnknownKeyword",
    "TsVoidKeyword",
    "LogicalExpression",
    "TsPropertySignature",
    "ReturnStatement",
    "FunctionBody",
    "ImportDeclaration",
    "JsxAttribute",
    "TsStringKeyword",
    "IfStatement",
    "ConditionalExpression",
    "JsxExpressionContainer",
    "BooleanLiteral",
    "NullLiteral",
    "TsTypeParameterInstantiation",
    "ParenthesizedExpression",
    "JsxText",
    "BlockStatement",
    "AssignmentExpression",
    "UnaryExpression",
    "ThisExpression",
    "JsxElement",
    "JsxOpeningElement",
    "JsxClosingElement",
    "YieldExpression",
    "TemplateElement",
    "Function",
    "TemplateLiteral",
    "SpreadElement",
    "TsUnionType",
    "ExportNamedDeclaration",
    "ChainExpression",
    "BindingProperty",
];

pub fn estree_decoder(schema: &Schema) -> Vec<RawOutput> {
    assert_formal_parameters_layout(schema);
    let mut outputs = vec![RawOutput {
        path: format!("{OUTPUT_DIR}/decode-runtime.js"),
        content: DECODE_RUNTIME.as_bytes().to_vec(),
    }];
    for (is_ts, suffix, name) in [(false, "js", "decodeJs"), (true, "ts", "decodeTs")] {
        outputs.push(RawOutput {
            path: format!("{OUTPUT_DIR}/decode-{suffix}.js"),
            content: decoder_source(schema, is_ts, name).into_bytes(),
        });
    }

    outputs
}

fn assert_formal_parameters_layout(schema: &Schema) {
    let formal = schema
        .types
        .iter()
        .find_map(|ty| match ty {
            AstType::Struct(ast) if ast.name == "FormalParameters" => Some(ast),
            _ => None,
        })
        .expect("FormalParameters struct must exist in schema");
    assert_eq!(formal.layout.extra_start_offset(), Some(4));
    for (idx, field) in formal.fields.iter().enumerate() {
        match field.name.as_str() {
            "items" => assert!(matches!(
                formal.layout.fields[idx],
                FieldLocation::Extra { index: 0 }
            )),
            "rest" => assert!(matches!(
                formal.layout.fields[idx],
                FieldLocation::Payload { offset: 0, .. }
            )),
            _ => {}
        }
    }
}

fn decoder_source(schema: &Schema, is_ts: bool, name: &str) -> String {
    let mut output = String::new();
    let decoder_enums: Vec<_> = ENUMS
        .iter()
        .filter(|(name, _)| {
            is_ts
                || !(*name == "Accessibility"
                    || *name == "ImportOrExportKind"
                    || name.starts_with("Ts"))
        })
        .collect();
    let mut enums = String::new();
    for (idx, (enum_name, values)) in decoder_enums.iter().enumerate() {
        writeln!(
            enums,
            "const ENUM_{idx} = [{}]; // {enum_name}",
            values.join(", ")
        )
        .unwrap();
    }
    output.push_str(&PREAMBLE.replace("__ENUMS__", enums.trim_end()));
    output.push('\n');

    let mut helpers = String::new();
    let mut hot_cases = String::new();
    let mut cold_cases = String::new();
    let mut formal_param_fn = String::new();
    let mut formal_param_kind: Option<usize> = None;
    let mut hot_kind_map = [0u8; 256];
    let mut next_hot_slot: u8 = 2; // 0 = cold, 1 = merged Identifier kinds
    let mut ident_emitted = false;

    let kinds = schema
        .types
        .iter()
        .filter_map(|ty| match ty {
            AstType::Struct(ast) => Some(ast),
            _ => None,
        })
        .enumerate();
    let is_identifier = |name: &str| {
        matches!(
            name,
            "IdentifierReference" | "BindingIdentifier" | "IdentifierName" | "LabelIdentifier"
        )
    };
    for (kind, ty) in kinds.clone() {
        if !is_ts && ty.name.starts_with("Ts") {
            continue;
        }
        if ty.name == "FormalParameter" {
            formal_param_kind = Some(kind);
            write_formal_parameter_fn(&mut formal_param_fn, ty, schema, is_ts);
        }
        let name = ty.name.as_str();
        let inline = is_ts && INLINE_HOT_TS_NODE_KINDS.contains(&name);
        let hot = if is_ts {
            inline || OUTLINED_HOT_TS_NODE_KINDS.contains(&name)
        } else {
            name != "FormalParameter" && HOT_JS_NODE_KINDS.contains(&name)
        };
        let (cases, tag, child_fn) = if !hot {
            (&mut cold_cases, kind, "node")
        } else if is_identifier(name) {
            hot_kind_map[kind] = 1;
            if ident_emitted {
                continue;
            }
            ident_emitted = true;
            if is_ts {
                for (other, ident) in kinds.clone() {
                    if other != kind && is_identifier(&ident.name) {
                        writeln!(hot_cases, "    case {other}:").unwrap();
                    }
                }
            }
            (&mut hot_cases, if is_ts { kind } else { 1 }, "nodeHot")
        } else if is_ts {
            (&mut hot_cases, kind, "nodeHot")
        } else {
            let slot = next_hot_slot;
            next_hot_slot += 1;
            hot_kind_map[kind] = slot;
            (&mut hot_cases, slot as usize, "nodeHot")
        };
        // Formal parameters and index signatures return early. TS functions
        // read typeOverride, and the program is always the root of a decode.
        let special = matches!(
            name,
            "FormalParameter" | "TsIndexSignatureParameter" | "TsFunction" | "Program"
        );
        if is_ts && !inline && !special {
            writeln!(
                cases,
                "    case {tag}: result = decode{name}(index, start, end, payloadI32); break;"
            )
            .unwrap();
            write_ts_node_helper(&mut helpers, ty, schema, child_fn);
        } else {
            write_node_case(cases, tag, ty, schema, is_ts, child_fn);
        }
    }

    if !is_ts {
        output.push_str("const HOT_KIND_MAP = new Uint8Array([");
        for (i, slot) in hot_kind_map.iter().enumerate() {
            if i > 0 {
                output.push(',');
            }
            write!(output, "{slot}").unwrap();
        }
        output.push_str("]);\n");
    }

    let singleton = if is_ts {
        "  if (len === 1) return [node(_i32[extraI32 + start])];\n"
    } else {
        ""
    };
    output.push_str(&MODULE_STATE_AND_ARRAY_HELPERS.replace("__SINGLETON__", singleton));
    if is_ts {
        output.push_str(TS_ATTACH_TYPE_HELPER);
        output.push_str(TS_ENUM_MEMBER_NAME_HELPER);
    }
    output.push_str(&formal_param_fn);
    output.push_str(&helpers);
    let fp_kind = formal_param_kind.expect("FormalParameter kind must exist");
    output.push_str(
        &(if is_ts {
            TS_FORMAL_PARAMETERS_HELPER.replace("__FP_KIND__", &fp_kind.to_string())
        } else {
            JS_FORMAL_PARAMETERS_HELPER.to_string()
        }),
    );

    // Hot dispatcher (1 parameter `index` in both JS and TS)
    writeln!(
        output,
        "\nconst nodeHot = ({PIFE_START} function nodeHot(index) {{"
    )
    .unwrap();
    output.push_str(if is_ts {
        RAW_NODE_PREAMBLE
    } else {
        MAPPED_NODE_PREAMBLE
    });
    output.push_str(&hot_cases);
    output.push_str(HOT_NODE_POSTAMBLE);
    writeln!(output, "}} {PIFE_END});").unwrap();

    // Cold dispatcher (only non-hot kinds; delegates hot kinds in deep-tree fallback mode)
    if is_ts {
        writeln!(
            output,
            "\nconst nodeCold = ({PIFE_START} function nodeCold(index, typeOverride) {{"
        )
        .unwrap();
    } else {
        writeln!(
            output,
            "\nconst nodeCold = ({PIFE_START} function nodeCold(index) {{"
        )
        .unwrap();
    }
    output.push_str(RAW_NODE_PREAMBLE);
    output.push_str(&cold_cases);
    if is_ts {
        // Every TS tag is covered by exactly one of the two switches.
        output.push_str(
            &TS_COLD_NODE_POSTAMBLE.replace("__KIND_COUNT__", &kinds.count().to_string()),
        );
    } else {
        output.push_str(COLD_NODE_POSTAMBLE);
    }
    writeln!(output, "}} {PIFE_END});").unwrap();

    output.push_str("\nlet node = nodeHot;\nlet unknownAstError = null;\n\n");

    writeln!(
        output,
        "export const {name} = ({PIFE_START} function {name}(buffer, src, options) {{"
    )
    .unwrap();
    output.push_str(DECODE_ENTRY_BODY);
    writeln!(output, "}} {PIFE_END});").unwrap();

    // Assign indices from the same filtered table used to emit the 1D enum arrays.
    for (index, (enum_name, _)) in decoder_enums.iter().enumerate() {
        output = output.replace(
            &format!("ENUM_LOOKUP(\"{enum_name}\","),
            &format!("ENUM_{index}["),
        );
        output = output.replace(
            &format!("optionalEnum(\"{enum_name}\","),
            &format!("optionalEnum(ENUM_{index},"),
        );
    }
    output
}

fn write_node_case(
    output: &mut String,
    kind: usize,
    ast: &AstStruct,
    schema: &Schema,
    is_ts: bool,
    child_fn: &str,
) {
    if ast.name == "FormalParameter" {
        writeln!(
            output,
            "    case {kind}: {{\n      if (semParentIds !== undefined) semParent = prevParent;\n      return formalParameter(index);\n    }}"
        )
        .unwrap();
        return;
    }
    writeln!(output, "    case {kind}: {{").unwrap();
    write_case_body(output, ast, schema, is_ts, child_fn);
    writeln!(output, "      break;\n    }}").unwrap();
}

fn write_ts_node_helper(output: &mut String, ast: &AstStruct, schema: &Schema, child_fn: &str) {
    writeln!(
        output,
        "function decode{}(index, start, end, payloadI32) {{",
        ast.name
    )
    .unwrap();
    output.push_str("  let result, extraId, s, e;\n");
    let mut body = String::new();
    write_case_body(&mut body, ast, schema, true, child_fn);
    for line in body.lines() {
        writeln!(output, "{}", line.strip_prefix("    ").unwrap_or(line)).unwrap();
    }
    output.push_str("  return result;\n}\n");
}

fn write_case_body(
    output: &mut String,
    ast: &AstStruct,
    schema: &Schema,
    is_ts: bool,
    child_fn: &str,
) {
    write_node_body(output, ast, schema, is_ts, child_fn);
    if ast.name == "MetaProperty" {
        output.push_str(
            "      if (f_meta.name === \"import\" && f_property.name === \"meta\") {\n        if (modImportMetas === undefined) modImportMetas = [result];\n        else modImportMetas.push(result);\n      }\n",
        );
    } else if ast.name == "ImportExpression" {
        output.push_str(
            "      if (modDynamicImports === undefined) modDynamicImports = [result];\n      else modDynamicImports.push(result);\n",
        );
    }
}

fn write_node_body(
    output: &mut String,
    ast: &AstStruct,
    schema: &Schema,
    is_ts: bool,
    child_fn: &str,
) {
    if ast.name == "FormalParameters" {
        if is_ts {
            output.push_str("      result = { params: formalParameters(index, NULL) };\n");
        } else {
            output.push_str("      result = { params: formalParameters(index) };\n");
        }
        return;
    }
    if ast.name == "RegExpLiteral" {
        output.push_str(
            "      const separator = !fromTransform ? source.lastIndexOf(\"/\", end - 1) : 0;\n",
        );
    }

    let layout = &ast.layout;
    let mut fields = Vec::new();
    let mut call_pure_flag: Option<String> = None;

    for (field_index, field) in ast.fields.iter().enumerate() {
        let skip = field.attrs.estree_skip;
        let field_ty = &schema.types[field.type_id];
        let (byte_loc, i32_loc) = match layout.fields[field_index] {
            FieldLocation::Payload { offset, .. } => {
                let b = if offset == 0 {
                    "(payloadI32 << 2)".to_string()
                } else {
                    format!("(payloadI32 << 2) + {offset}")
                };
                let i = if offset % 4 == 0 {
                    let word = offset / 4;
                    Some(if word == 0 {
                        "payloadI32".to_string()
                    } else {
                        format!("payloadI32 + {word}")
                    })
                } else {
                    None
                };
                (b, i)
            }
            FieldLocation::Extra { index } => {
                let i = if index == 0 {
                    "extraI32 + extraId".to_string()
                } else {
                    format!("extraI32 + extraId + {index}")
                };
                let b = format!("({i}) << 2");
                (b, Some(i))
            }
            FieldLocation::Flags { shift, mask } => {
                let raw = if shift == 0 {
                    format!("(bytes[nodeFlags + index] & {mask})")
                } else {
                    format!("((bytes[nodeFlags + index] >> {shift}) & {mask})")
                };
                if skip {
                    if matches!(
                        ast.name.as_str(),
                        "CallExpression" | "NewExpression" | "TaggedTemplateExpression"
                    ) && field.name == "pure"
                    {
                        call_pure_flag = Some(raw);
                    }
                    continue;
                }
                let expression = match field_ty {
                    AstType::Primitive(p) if p.name == "bool" => format!("{raw} !== 0"),
                    AstType::Primitive(p) => format!("ENUM_LOOKUP(\"{}\",{raw}]", p.name),
                    _ => unreachable!("unexpected flags field type"),
                };
                fields.push(DecodedField {
                    name: estree_field_name(&ast.name, &field.name),
                    expression,
                    word_pair: None,
                    raw_i32: None,
                });
                continue;
            }
        };
        if skip {
            continue;
        }
        // These fields are source-backed, and node spans use UTF-16 offsets.
        let expression = match (ast.name.as_str(), field.name.as_str()) {
            (
                "IdentifierReference"
                | "BindingIdentifier"
                | "IdentifierName"
                | "LabelIdentifier"
                | "PrivateIdentifier"
                | "JsxIdentifier",
                "name",
            ) => {
                let name_start = read_i32(&byte_loc, i32_loc.as_deref(), 0);
                let name_end = read_i32(&byte_loc, i32_loc.as_deref(), 1);
                let span_start = if ast.name == "PrivateIdentifier" {
                    "start + 1"
                } else {
                    "start"
                };
                format!(
                    "(!fromTransform && (s = {name_start}) < sourceLength ? sliceSource({span_start}, end) : str({name_start}, {name_end}))"
                )
            }
            ("StringLiteral", "value")
            | ("TemplateElement", "cooked")
            | ("Directive", "value")
            | ("Hashbang", "value") => {
                let value_start = read_i32(&byte_loc, i32_loc.as_deref(), 0);
                let value_end = read_i32(&byte_loc, i32_loc.as_deref(), 1);
                let (slice_start, slice_end) = match ast.name.as_str() {
                    "StringLiteral" => ("start + 1", "end - 1"),
                    "Directive" => ("f_expression.start + 1", "f_expression.end - 1"),
                    "Hashbang" => ("start + 2", "end"),
                    _ => ("start", "end"),
                };
                format!(
                    "((s = {value_start}) === (e = {value_end}) ? \"\" : !fromTransform && s < sourceLength ? sliceSource({slice_start}, {slice_end}) : str(s, e))"
                )
            }
            ("StringLiteral", "raw") => {
                let raw_start = read_i32(&byte_loc, i32_loc.as_deref(), 0);
                let raw_end = read_i32(&byte_loc, i32_loc.as_deref(), 1);
                format!(
                    "(!fromTransform ? source.slice(start, end) : ((s = {raw_start}) === (e = {raw_end}) ? JSON.stringify(f_value) : str(s, e)))"
                )
            }
            ("NumericLiteral", "raw") => {
                let raw_start = read_i32(&byte_loc, i32_loc.as_deref(), 0);
                let raw_end = read_i32(&byte_loc, i32_loc.as_deref(), 1);
                format!(
                    "(!fromTransform ? sliceSource(start, end) : ((s = {raw_start}) === NULL || s === (e = {raw_end}) ? String(f_value) : str(s, e)))"
                )
            }
            ("TemplateElement", "raw") => {
                let raw_start = read_i32(&byte_loc, i32_loc.as_deref(), 0);
                let raw_end = read_i32(&byte_loc, i32_loc.as_deref(), 1);
                let from_source = if is_ts {
                    "source.slice(start, end)"
                } else {
                    r#"source.slice(start, end).replace(/\r\n?/g, "\n")"#
                };
                format!("(!fromTransform ? {from_source} : str({raw_start}, {raw_end}))")
            }
            ("JsxText", "value") => "source.slice(start, end)".into(),
            ("BigIntLiteral", "raw") => {
                let raw_start = read_i32(&byte_loc, i32_loc.as_deref(), 0);
                let raw_end = read_i32(&byte_loc, i32_loc.as_deref(), 1);
                format!(
                    "(!fromTransform ? source.slice(start, end - 1) : str({raw_start}, {raw_end}))"
                )
            }
            ("RegExpLiteral", "pattern") => {
                let p_start = read_i32(&byte_loc, i32_loc.as_deref(), 0);
                let p_end = read_i32(&byte_loc, i32_loc.as_deref(), 1);
                format!(
                    "(!fromTransform ? source.slice(start + 1, separator) : str({p_start}, {p_end}))"
                )
            }
            ("RegExpLiteral", "flags") => {
                let f_start = read_i32(&byte_loc, i32_loc.as_deref(), 0);
                let f_end = read_i32(&byte_loc, i32_loc.as_deref(), 1);
                format!(
                    "(!fromTransform ? source.slice(separator + 1, end) : str({f_start}, {f_end}))"
                )
            }
            _ => read_expression(field_ty, schema, &byte_loc, i32_loc.as_deref(), child_fn),
        };
        let field_name = estree_field_name(&ast.name, &field.name);
        let word_pair = match field_ty {
            AstType::SubRange(_) => true,
            AstType::Primitive(p) if matches!(p.name, "AstUtf8" | "AstWtf8") => true,
            _ => false,
        }
        .then(|| {
            (
                read_i32(&byte_loc, i32_loc.as_deref(), 0),
                read_i32(&byte_loc, i32_loc.as_deref(), 1),
            )
        });
        let raw_i32 = matches!(
            field_ty,
            AstType::Struct(_) | AstType::Enum(_) | AstType::Option(_) | AstType::SubRange(_)
        )
        .then(|| read_i32(&byte_loc, i32_loc.as_deref(), 0));
        fields.push(DecodedField {
            name: field_name,
            expression,
            word_pair,
            raw_i32,
        });
    }

    let mut body = String::new();
    if is_special_node(&ast.name) {
        write_special_node(&mut body, &ast.name, &fields, is_ts);
    } else {
        write_generic_node(&mut body, &ast.name, &fields, is_ts);
    }
    if let Some(pure_raw) = call_pure_flag {
        writeln!(
            body,
            "      if (pureCalls !== undefined && {pure_raw} !== 0) pureCalls.add(result);"
        )
        .unwrap();
    }
    if body.contains("extraId") {
        let offset = layout
            .extra_start_offset()
            .expect("extra fields need a payload pointer");
        let word = offset / 4;
        if word == 0 {
            writeln!(output, "      extraId = _i32[payloadI32];").unwrap();
        } else {
            writeln!(output, "      extraId = _i32[payloadI32 + {word}];").unwrap();
        }
    }
    output.push_str(&body);
}

struct DecodedField {
    name: String,
    expression: String,
    word_pair: Option<(String, String)>,
    raw_i32: Option<String>,
}

fn read_expression(
    ty: &AstType,
    schema: &Schema,
    byte_loc: &str,
    i32_loc: Option<&str>,
    child_fn: &str,
) -> String {
    match ty {
        AstType::Struct(_) | AstType::Enum(_) => {
            format!("{child_fn}({})", read_i32(byte_loc, i32_loc, 0))
        }
        AstType::SubRange(range) => {
            let inner = &schema.types[range.inner_type_id];
            let start = read_i32(byte_loc, i32_loc, 0);
            let end = read_i32(byte_loc, i32_loc, 1);
            if matches!(inner, AstType::Option(_)) {
                format!("nodeArrayHoles({start}, {end})")
            } else {
                format!("nodeArray({start}, {end})")
            }
        }
        AstType::Option(option) => match &schema.types[option.inner_type_id] {
            AstType::Struct(_) | AstType::Enum(_) => {
                format!("optionalNode({})", read_i32(byte_loc, i32_loc, 0))
            }
            AstType::Primitive(primitive) if primitive.name == "ImportPhase" => {
                format!("optionalEnum(\"ImportPhase\", bytes[{byte_loc}])")
            }
            AstType::Primitive(primitive) if matches!(primitive.name, "ScopeId" | "SymbolId") => {
                "undefined".into()
            }
            AstType::Primitive(primitive) if primitive.name == "Span" => {
                let start = read_i32(byte_loc, i32_loc, 0);
                let end = read_i32(byte_loc, i32_loc, 1);
                format!("{{ start: {start}, end: {end} }}")
            }
            AstType::Primitive(primitive) if primitive.name == "AstUtf8" => {
                panic!("optional source strings need a field-specific decoder")
            }
            inner => panic!("unsupported optional decoder type: {}", inner.name()),
        },
        AstType::Primitive(primitive) => match primitive.name {
            "AstUtf8" | "AstWtf8" => {
                panic!("source strings need a field-specific decoder")
            }
            "bool" => format!("bytes[{byte_loc}] !== 0"),
            "u8" => format!("bytes[{byte_loc}]"),
            "i8" => format!("((bytes[{byte_loc}] << 24) >> 24)"),
            "u16" => format!("(bytes[{byte_loc}] | (bytes[({byte_loc}) + 1] << 8))"),
            "i16" => {
                format!("(((bytes[{byte_loc}] | (bytes[({byte_loc}) + 1] << 8)) << 16) >> 16)")
            }
            "u32" => read_u32(byte_loc, i32_loc),
            "i32" => read_i32(byte_loc, i32_loc, 0),
            "f64" => match i32_loc {
                Some(loc) => format!("readF64(_i32, {loc})"),
                None => panic!("unaligned f64 field at {byte_loc}"),
            },
            "Span" => {
                let start = read_i32(byte_loc, i32_loc, 0);
                let end = read_i32(byte_loc, i32_loc, 1);
                format!("{{ start: {start}, end: {end} }}")
            }
            "ScopeId" | "SymbolId" => "undefined".into(),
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
                        | "ImportOrExportKind"
                        | "TsTypeOperatorKind"
                        | "TsMethodSignatureKind"
                        | "TsModuleDeclarationKind"
                        | "TsMappedTypeModifier"
                ) =>
            {
                format!("ENUM_LOOKUP(\"{name}\",bytes[{byte_loc}]]")
            }
            name => panic!("unsupported primitive decoder type: {name}"),
        },
    }
}

fn read_i32(byte_loc: &str, i32_loc: Option<&str>, word_offset: usize) -> String {
    match i32_loc {
        Some(loc) if word_offset == 0 => format!("_i32[{loc}]"),
        Some(loc) => format!("_i32[{loc} + {word_offset}]"),
        None => {
            let b = if word_offset == 0 {
                byte_loc.to_string()
            } else {
                format!("({byte_loc}) + {}", word_offset * 4)
            };
            format!(
                "(bytes[{b}] | (bytes[({b}) + 1] << 8) | (bytes[({b}) + 2] << 16) | (bytes[({b}) + 3] << 24))"
            )
        }
    }
}

fn read_u32(byte_loc: &str, i32_loc: Option<&str>) -> String {
    format!("({} >>> 0)", read_i32(byte_loc, i32_loc, 0))
}

fn write_generic_node(output: &mut String, name: &str, fields: &[DecodedField], is_ts: bool) {
    let active_fields: Vec<&DecodedField> = fields
        .iter()
        .filter(|field| is_ts || !is_ts_field(name, &field.name))
        .collect();
    write_object_literal(
        output,
        name,
        &active_fields,
        if is_ts { ts_extra_fields(name) } else { &[] },
        6,
    );
}

fn expr_may_call_or_alloc(expr: &str) -> bool {
    expr.contains("node")
        || expr.contains("optional")
        || expr.contains("source.slice")
        || expr.contains("sliceSource(")
        || expr.contains("str(")
        || expr.contains("readF64(")
        || expr.contains("formalParameters(")
        || expr.contains("{ start:")
}

fn write_object_literal(
    output: &mut String,
    name: &str,
    fields: &[&DecodedField],
    extras: &[(&str, &str)],
    indent: usize,
) {
    let padding = " ".repeat(indent);
    // Evaluate all child calls and allocations bottom-up before allocating the
    // parent JSObject so V8 eliminates write barriers and avoids Old-to-New GC refs.
    let hoist = fields
        .iter()
        .any(|field| expr_may_call_or_alloc(&field.expression));
    if hoist {
        for field in fields {
            writeln!(
                output,
                "{padding}const f_{} = {};",
                field.name, field.expression
            )
            .unwrap();
        }
    }
    writeln!(
        output,
        "{padding}result = {{ type: \"{}\", start, end,",
        estree_type(name)
    )
    .unwrap();
    for field in fields {
        if hoist {
            writeln!(output, "{padding}  {}: f_{},", field.name, field.name).unwrap();
        } else {
            writeln!(output, "{padding}  {}: {},", field.name, field.expression).unwrap();
        }
    }
    for (field, value) in extras {
        writeln!(output, "{padding}  {field}: {value},").unwrap();
    }
    writeln!(output, "{padding}}};").unwrap();
}

fn is_special_node(name: &str) -> bool {
    matches!(
        name,
        "Program"
            | "FunctionBody"
            | "TsModuleBlock"
            | "FormalParameter"
            | "FormalParameterRest"
            | "VariableDeclarator"
            | "CatchClause"
            | "TsIndexSignatureParameter"
            | "FormalParameters"
            | "Function"
            | "TsFunction"
            | "ArrowFunctionExpression"
            | "Directive"
            | "StringLiteral"
            | "NumericLiteral"
            | "BigIntLiteral"
            | "BooleanLiteral"
            | "NullLiteral"
            | "RegExpLiteral"
            | "TemplateElement"
            | "Class"
            | "MethodDefinition"
            | "TsMethodDefinition"
            | "PropertyDefinition"
            | "UnaryExpression"
            | "BindingProperty"
            | "ArrayPattern"
            | "ObjectPattern"
            | "JsxText"
            | "TsFunctionType"
            | "TsConstructorType"
            | "TsMethodSignature"
            | "TsCallSignatureDeclaration"
            | "TsConstructSignatureDeclaration"
            | "TsMappedType"
            | "TsModuleDeclaration"
            | "TsGlobalDeclaration"
            | "TsThisParameter"
    )
}

fn field_raw_i32<'a>(fields: &'a [DecodedField], name: &str) -> &'a str {
    fields
        .iter()
        .find(|f| f.name == name)
        .and_then(|f| f.raw_i32.as_deref())
        .unwrap_or_else(|| panic!("missing {name} raw i32 field"))
}

fn field_word_pair<'a>(fields: &'a [DecodedField], name: &str) -> (&'a str, &'a str) {
    fields
        .iter()
        .find(|f| f.name == name)
        .and_then(|f| f.word_pair.as_ref())
        .map(|(start, end)| (start.as_str(), end.as_str()))
        .unwrap_or_else(|| panic!("missing {name} 2-word field"))
}

fn write_special_node(output: &mut String, name: &str, fields: &[DecodedField], is_ts: bool) {
    let mut body = String::new();
    {
        let output = &mut body;
        match name {
            "Program" => {
                writeln!(output, "      const body = {};", combined_body_expression(fields))
                    .unwrap();
                output.push_str("      result = { type: \"Program\", start, end, sourceType, hashbang: f_hashbang, body };\n");
            }
            "FunctionBody" | "TsModuleBlock" => {
                writeln!(output, "      const body = {};", combined_body_expression(fields))
                    .unwrap();
                writeln!(
                    output,
                    "      result = {{ type: \"{}\", start, end, body }};",
                    if name == "TsModuleBlock" {
                        "TSModuleBlock"
                    } else {
                        "BlockStatement"
                    },
                )
                .unwrap();
            }
            "FormalParameter" => {
                if is_ts {
                    let (dec_start, dec_end) = field_word_pair(fields, "decorators");
                    writeln!(
                        output,
                        "      const decStart = {dec_start}, decEnd = {dec_end};"
                    )
                    .unwrap();
                    output.push_str(
                        r#"      const pDecorators = decStart === decEnd ? null : nodeArray(decStart, decEnd);
      if (f_initializer === null) {
        f_pattern.optional = f_optional;
        if (f_typeAnnotation !== null) f_pattern.typeAnnotation = f_typeAnnotation;
        f_pattern.end = end;
        if (pDecorators !== null) f_pattern.decorators = pDecorators;
        if (semParentIds !== undefined) {
          const patternId = _i32[payloadI32];
          if (f_typeAnnotation !== null) semParentIds[_i32[extraI32 + extraId + 2]] = patternId;
          if (pDecorators !== null) {
            for (let i = decStart; i < decEnd; i++) semParentIds[_i32[extraI32 + i]] = patternId;
          }
        }
        result = f_pattern;
      } else {
        const left = f_pattern;
        left.optional = f_optional;
        if (f_typeAnnotation !== null) {
          left.typeAnnotation = f_typeAnnotation;
          left.end = f_typeAnnotation.end;
        } else if (f_optional) {
          left.end += 1;
        }
        result = {
          type: "AssignmentPattern", start: left.start, end,
          left, right: f_initializer,
          decorators: pDecorators ?? [], optional: false, typeAnnotation: null,
        };
        if (semParentIds !== undefined) {
          semNodesById[index] = result;
          semParentIds[index] = semParent;
          result[NODE_ID] = index;
          const leftId = _i32[payloadI32];
          semParentIds[leftId] = index;
          semParentIds[_i32[extraI32 + extraId + 3]] = index;
          if (f_typeAnnotation !== null) semParentIds[_i32[extraI32 + extraId + 2]] = leftId;
          if (pDecorators !== null) {
            for (let i = decStart; i < decEnd; i++) semParentIds[_i32[extraI32 + i]] = index;
          }
        }
      }
"#,
                    );
                } else {
                    output.push_str("      const left = f_pattern;\n");
                    output.push_str(
                        "      if (f_initializer === null) {\n        result = left;\n        result.end = end;\n",
                    );
                    output.push_str(
                        r#"      } else {
        result = { type: "AssignmentPattern", start: left.start, end, left, right: f_initializer };
        if (semParentIds !== undefined) {
          semNodesById[index] = result;
          semParentIds[index] = semParent;
          result[NODE_ID] = index;
          semParentIds[_i32[payloadI32]] = index;
          semParentIds[_i32[extraI32 + extraId + 3]] = index;
        }
"#,
                    );
                    output.push_str("      }\n");
                }
            }
            "FormalParameterRest" => {
                output.push_str(if is_ts {
                    "      result = { type: \"RestElement\", start, end, argument: f_argument, decorators: f_decorators, optional: false, typeAnnotation: f_typeAnnotation, value: null };\n"
                } else {
                    "      result = { type: \"RestElement\", start, end, argument: f_argument };\n"
                });
            }
            "VariableDeclarator" => {
                if is_ts {
                    let id_i32 = field_raw_i32(fields, "id");
                    let type_i32 = field_raw_i32(fields, "typeAnnotation");
                    writeln!(
                        output,
                        "      if (f_typeAnnotation !== null) attachTypeAnnotation(f_id, f_typeAnnotation, {id_i32}, {type_i32});\n      result = {{ type: \"VariableDeclarator\", start, end, id: f_id, init: f_init, definite: f_definite }};"
                    )
                    .unwrap();
                } else {
                    output.push_str(
                        "      result = { type: \"VariableDeclarator\", start, end, id: f_id, init: f_init };\n",
                    );
                }
            }
            "CatchClause" => {
                if is_ts {
                    let param_i32 = field_raw_i32(fields, "param");
                    let type_i32 = field_raw_i32(fields, "typeAnnotation");
                    writeln!(
                        output,
                        "      if (f_param !== null && f_typeAnnotation !== null) attachTypeAnnotation(f_param, f_typeAnnotation, {param_i32}, {type_i32});\n      result = {{ type: \"CatchClause\", start, end, param: f_param, body: f_body }};"
                    )
                    .unwrap();
                } else {
                    output.push_str(
                        "      result = { type: \"CatchClause\", start, end, param: f_param, body: f_body };\n",
                    );
                }
            }
            "TsIndexSignatureParameter" => {
                let name_i32 = field_raw_i32(fields, "name");
                let type_i32 = field_raw_i32(fields, "typeAnnotation");
                writeln!(
                    output,
                    r#"      f_name.start = start;
      f_name.end = end;
      f_name.typeAnnotation = f_typeAnnotation;
      if (semParentIds !== undefined) {{
        semParent = prevParent;
        const nameId = {name_i32};
        semParentIds[nameId] = prevParent;
        semParentIds[{type_i32}] = nameId;
      }}
      return f_name;"#
                )
                .unwrap();
            }
            "FormalParameters" => unreachable!("handled directly in write_node_case"),
            "Function" => {
                let params_i32 = field_raw_i32(fields, "params");
                if is_ts {
                    let this_i32 = field_raw_i32(fields, "thisParam");
                    writeln!(
                        output,
                        "      const params = formalParameters({params_i32}, {this_i32});"
                    )
                    .unwrap();
                    output.push_str(
                        r#"      result = {
        type: f_functionType, start, end,
        id: f_id,
        generator: f_generator,
        async: f_async,
        params,
        body: f_body,
        expression: false,
        typeParameters: f_typeParameters,
        returnType: f_returnType,
        declare: false,
      };
"#,
                    );
                } else {
                    writeln!(output, "      const params = formalParameters({params_i32});")
                        .unwrap();
                    output.push_str(
                        r#"      result = {
        type: f_functionType, start, end,
        id: f_id,
        generator: f_generator,
        async: f_async,
        params,
        body: f_body,
        expression: false,
      };
"#,
                    );
                }
            }
            "TsFunction" => {
                let params_i32 = field_raw_i32(fields, "params");
                let this_i32 = field_raw_i32(fields, "thisParam");
                writeln!(
                    output,
                    "      const params = formalParameters({params_i32}, {this_i32});"
                )
                .unwrap();
                output.push_str(
                    r#"      result = {
        type: typeOverride ?? "TSDeclareFunction",
        start, end,
        id: f_id,
        generator: f_generator,
        async: f_async,
        params,
        body: null,
        expression: false,
        typeParameters: f_typeParameters,
        returnType: f_returnType,
        declare: f_declare,
      };
"#,
                );
            }
            "ArrowFunctionExpression" => {
                let params_i32 = field_raw_i32(fields, "params");
                if is_ts {
                    writeln!(
                        output,
                        "      const params = formalParameters({params_i32}, NULL);"
                    )
                    .unwrap();
                    output.push_str(
                        r#"      result = {
        type: "ArrowFunctionExpression", start, end,
        id: null, generator: false, async: f_async,
        params,
        body: f_body, expression: f_expression,
        typeParameters: f_typeParameters,
        returnType: f_returnType,
      };
"#,
                    );
                } else {
                    writeln!(output, "      const params = formalParameters({params_i32});")
                        .unwrap();
                    output.push_str(
                        r#"      result = {
        type: "ArrowFunctionExpression", start, end,
        id: null, generator: false, async: f_async,
        params,
        body: f_body, expression: f_expression,
      };
"#,
                    );
                }
            }
            "Directive" => output.push_str(
                r#"      result = {
        type: "ExpressionStatement", start, end,
        expression: f_expression, directive: f_value,
      };
"#,
            ),
            "StringLiteral" => output.push_str(
                "      result = { type: \"Literal\", start, end, value: f_value, raw: f_raw };\n",
            ),
            "NumericLiteral" => output.push_str(
                "      result = { type: \"Literal\", start, end, value: f_value, raw: f_raw };\n",
            ),
            "BigIntLiteral" => output.push_str(
                r#"      const value = BigInt(f_raw.replaceAll("_", ""));
      const raw = !fromTransform ? source.slice(start, end) : f_raw + "n";
      const bigint = value.toString();
      result = { type: "Literal", start, end, value, raw, bigint };
"#,
            ),
            "BooleanLiteral" => output.push_str(
                r#"      result = {
        type: "Literal", start, end,
        value: f_value, raw: f_value ? "true" : "false",
      };
"#,
            ),
            "NullLiteral" => output.push_str(
                "      result = { type: \"Literal\", start, end, value: null, raw: \"null\" };\n",
            ),
            "RegExpLiteral" => output.push_str(
                r#"      let value = null;
      try {
        value = new RegExp(f_pattern, f_flags);
      } catch {}
      const raw = !fromTransform ? source.slice(start, end) : "/" + f_pattern + "/" + f_flags;
      const flags = [...f_flags].sort().join("");
      const regex = { pattern: f_pattern, flags };
      result = {
        type: "Literal", start, end, value,
        raw,
        regex,
      };
"#,
            ),
            "TemplateElement" => {
                let (val_s, val_e) = field_word_pair(fields, "cooked");
                let (raw_s, raw_e) = field_word_pair(fields, "raw");
                output.push_str("      let raw, cooked;\n      if (!fromTransform) {\n        const rawSlice = source.slice(start, end);\n");
                if is_ts {
                    output.push_str("        raw = rawSlice;\n");
                } else {
                    output.push_str(
                        "        raw = rawSlice.indexOf(\"\\r\") === -1 ? rawSlice : rawSlice.replace(/\\r\\n?/g, \"\\n\");\n",
                    );
                }
                writeln!(
                    output,
                    "        cooked = f_isCookedUndefined ? null : ((s = {val_s}) === (e = {val_e}) ? \"\" : s < sourceLength ? rawSlice : str(s, e));"
                )
                .unwrap();
                writeln!(
                    output,
                    "      }} else {{\n        raw = str({raw_s}, {raw_e});\n        cooked = f_isCookedUndefined ? null : str({val_s}, {val_e});\n      }}"
                )
                .unwrap();
                output.push_str("      const value = { raw, cooked };\n");
                if is_ts {
                    output.push_str("      const emptySpan = start === 0 && end === 0;\n      result = { type: \"TemplateElement\", start: emptySpan ? 0 : start - 1, end: emptySpan ? 0 : f_tail ? end + 1 : end + 2, value, tail: f_tail };\n");
                } else {
                    output.push_str("      result = { type: \"TemplateElement\", start, end, value, tail: f_tail };\n");
                }
            }
            "Class" => {
                output.push_str(
                    r#"      result = {
        type: f_classType, start, end,
        decorators: f_decorators,
        id: f_id,
        superClass: f_superClass,
        body: f_body,
"#,
                );
                if is_ts {
                    output.push_str("        typeParameters: f_typeParameters,\n        superTypeArguments: f_superTypeArguments,\n        implements: f_implements,\n        abstract: f_abstract,\n        declare: f_declare,\n");
                }
                output.push_str("      };\n");
            }
            "MethodDefinition" | "TsMethodDefinition" => {
                writeln!(
                    output,
                    "      result = {{\n        type: {},",
                    if is_ts {
                        "f_abstract ? \"TSAbstractMethodDefinition\" : \"MethodDefinition\""
                    } else {
                        "\"MethodDefinition\""
                    }
                )
                .unwrap();
                output.push_str(
                    r#"        start, end,
        decorators: f_decorators,
        key: f_key,
        value: f_value,
        kind: f_kind,
        computed: f_computed,
        static: f_static,
"#,
                );
                if is_ts {
                    output.push_str("        override: f_override,\n        optional: f_optional,\n        accessibility: f_accessibility,\n");
                }
                output.push_str("      };\n");
            }
            "PropertyDefinition" => {
                output.push_str("      const accessor = f_accessor;\n      result = {\n");
                output.push_str(if is_ts {
                    "        type: f_abstract ? (accessor ? \"TSAbstractAccessorProperty\" : \"TSAbstractPropertyDefinition\") : (accessor ? \"AccessorProperty\" : \"PropertyDefinition\"),\n"
                } else {
                    "        type: accessor ? \"AccessorProperty\" : \"PropertyDefinition\",\n"
                });
                output.push_str(
                    r#"        start, end,
        decorators: f_decorators,
        key: f_key,
        value: f_value,
        computed: f_computed,
        static: f_static,
"#,
                );
                if is_ts {
                    output.push_str("        typeAnnotation: f_typeAnnotation,\n        declare: f_declare,\n        override: f_override,\n        optional: f_optional,\n        definite: f_definite,\n        readonly: f_readonly,\n        accessibility: f_accessibility,\n");
                }
                output.push_str("      };\n");
            }
            "UnaryExpression" => output.push_str(
                r#"      result = {
        type: "UnaryExpression", start, end,
        operator: f_operator, prefix: true, argument: f_argument,
      };
"#,
            ),
            "BindingProperty" => {
                output.push_str(
                    r#"      result = {
        type: "Property", start, end, kind: "init",
        key: f_key, value: f_value,
        method: false, shorthand: f_shorthand, computed: f_computed,
"#,
                );
                if is_ts {
                    output.push_str("        optional: false,\n");
                }
                output.push_str("      };\n");
            }
            "ArrayPattern" => {
                let (elem_start, elem_end) = field_word_pair(fields, "elements");
                let rest_i32 = field_raw_i32(fields, "rest");
                writeln!(
                    output,
                    "      const elements = nodeArrayHolesRest({elem_start}, {elem_end}, {rest_i32});"
                )
                .unwrap();
                output.push_str(if is_ts {
                    "      result = { type: \"ArrayPattern\", start, end, elements, decorators: [], optional: false, typeAnnotation: null };\n"
                } else {
                    "      result = { type: \"ArrayPattern\", start, end, elements };\n"
                });
            }
            "ObjectPattern" => {
                let (prop_start, prop_end) = field_word_pair(fields, "properties");
                let rest_i32 = field_raw_i32(fields, "rest");
                writeln!(
                    output,
                    "      const properties = nodeArrayRest({prop_start}, {prop_end}, {rest_i32});"
                )
                .unwrap();
                output.push_str(if is_ts {
                    "      result = { type: \"ObjectPattern\", start, end, properties, decorators: [], optional: false, typeAnnotation: null };\n"
                } else {
                    "      result = { type: \"ObjectPattern\", start, end, properties };\n"
                });
            }
            "JsxText" => output.push_str(
                r#"      const valueStart = _i32[payloadI32];
      const valueEnd = _i32[payloadI32 + 1];
      let raw, value;
      if (!fromTransform) {
        raw = source.slice(start, end);
        value = valueStart === valueEnd ? "" : valueStart < sourceLength ? raw : str(valueStart, valueEnd);
      } else {
        value = str(valueStart, valueEnd);
        raw = value;
      }
      result = { type: "JSXText", start, end, value, raw };
"#,
            ),
            "TsFunctionType"
            | "TsConstructorType"
            | "TsMethodSignature"
            | "TsCallSignatureDeclaration"
            | "TsConstructSignatureDeclaration" => {
                let params_i32 = field_raw_i32(fields, "params");
                if matches!(
                    name,
                    "TsFunctionType" | "TsMethodSignature" | "TsCallSignatureDeclaration"
                ) {
                    let this_i32 = field_raw_i32(fields, "thisParam");
                    writeln!(
                        output,
                        "      const params = formalParameters({params_i32}, {this_i32});"
                    )
                    .unwrap();
                } else {
                    writeln!(
                        output,
                        "      const params = formalParameters({params_i32}, NULL);"
                    )
                    .unwrap();
                }
                writeln!(
                    output,
                    "      result = {{\n        type: \"{}\", start, end,",
                    estree_type(name)
                )
                .unwrap();
                if name == "TsConstructorType" {
                    output.push_str("        abstract: f_abstract,\n");
                }
                if name == "TsMethodSignature" {
                    output.push_str(
                        r#"        key: f_key,
        computed: f_computed,
        optional: f_optional,
        kind: f_kind,
"#,
                    );
                }
                output.push_str(
                    r#"        typeParameters: f_typeParameters,
        params,
        returnType: f_returnType,
"#,
                );
                if name == "TsMethodSignature" {
                    output.push_str(
                        "        accessibility: null,\n        readonly: false,\n        static: false,\n",
                    );
                }
                output.push_str("      };\n");
            }
            "TsMappedType" => output.push_str(
                r#"      result = {
        type: "TSMappedType", start, end,
        key: f_key, constraint: f_constraint,
        nameType: f_nameType, typeAnnotation: f_typeAnnotation,
        optional: f_optional === null ? false : f_optional,
        readonly: f_readonly,
      };
"#,
            ),
            "TsModuleDeclaration" => output.push_str(
                r#"      result = f_body === null
        ? { type: "TSModuleDeclaration", start, end, id: f_id, kind: f_kind, declare: f_declare, global: false }
        : { type: "TSModuleDeclaration", start, end, id: f_id, kind: f_kind, declare: f_declare, global: false, body: f_body };
      if (f_attributes !== null) result.attributes = f_attributes;
"#,
            ),
            "TsGlobalDeclaration" => output.push_str(
                r#"      result = {
        type: "TSModuleDeclaration", start, end,
        id: f_id, body: f_body, kind: "global",
        declare: f_declare, global: true,
      };
"#,
            ),
            "TsThisParameter" => output.push_str(
                r#"      result = {
        type: "Identifier", start, end,
        decorators: [], name: "this", optional: false,
        typeAnnotation: f_typeAnnotation,
      };
"#,
            ),
            _ => unreachable!("missing special ESTree decoder for {name}"),
        }
    }
    for field in fields {
        if references_field(&body, &field.name) {
            if name == "TsMethodDefinition" && field.name == "value" {
                let value_index = field_raw_i32(fields, "value");
                writeln!(
                    output,
                    "      const f_value = nodeCold({value_index}, \"TSEmptyBodyFunctionExpression\");"
                )
                .unwrap();
                continue;
            }
            writeln!(
                output,
                "      const f_{} = {};",
                field.name, field.expression
            )
            .unwrap();
        }
    }
    output.push_str(&body);
}

fn combined_body_expression(fields: &[DecodedField]) -> String {
    let (dir_start, dir_end) = field_word_pair(fields, "directives");
    let (body_start, body_end) = field_word_pair(fields, "body");
    format!("nodeArrayPair({dir_start}, {dir_end}, {body_start}, {body_end})")
}

fn write_formal_parameter_fn(output: &mut String, ast: &AstStruct, schema: &Schema, is_ts: bool) {
    output.push_str("function formalParameter(index) {\n");
    output.push_str("  const spanI32 = 10 + (index << 1);\n");
    output.push_str("  const end = _i32[spanI32 + 1];\n");
    output.push_str("  const payloadI32 = payloadsI32 + (index << 1);\n");
    output.push_str("  let result, extraId;\n");
    write_node_body(output, ast, schema, is_ts, "node");
    output.push_str("  return result;\n}\n");
}

fn references_field(body: &str, field: &str) -> bool {
    let identifier = format!("f_{field}");
    body.match_indices(&identifier).any(|(start, _)| {
        body.as_bytes()
            .get(start + identifier.len())
            .is_none_or(|next| !next.is_ascii_alphanumeric() && *next != b'_' && *next != b'$')
    })
}

const DECODE_RUNTIME: &str = r#"// generated by tasks/ast_tools, do not edit

export const NATIVE_LITTLE_ENDIAN =
  new Uint8Array(new Int32Array([1]).buffer)[0] === 1;
export const utf8Slice = typeof Buffer !== "undefined" &&
  typeof Buffer.prototype.utf8Slice === "function"
  ? Buffer.prototype.utf8Slice
  : (() => {
      const decoder = new TextDecoder("utf-8", { ignoreBOM: true });
      return function(start, end) {
        return decoder.decode(this.subarray(start, end));
      };
    })();
const fromCharCode = String.fromCharCode;
export const ASCII_CHARS = Array(128);
for (let code = 0; code < 128; code++) {
  ASCII_CHARS[code] = fromCharCode(code);
}
const shortStringChars = Array(65);
for (let length = 0; length <= 64; length++) {
  shortStringChars[length] = Array(length).fill(0);
}

export function decodePool(buf, start, end) {
  const length = end - start;
  if (length === 1) {
    const byte = buf[start];
    if (byte < 0x80) return ASCII_CHARS[byte];
  }
  if (length <= 64) {
    const chars = shortStringChars[length];
    let i = 0;
    for (; i < length; i++) {
      const byte = buf[start + i];
      if (byte >= 0x80) break;
      chars[i] = byte;
    }
    if (i === length) return fromCharCode.apply(null, chars);
  }
  let hasSurrogate = false;
  for (let i = start; i < end; i++) {
    if (buf[i] === 0xed) {
      hasSurrogate = true;
      break;
    }
  }
  if (!hasSurrogate) return utf8Slice.call(buf, start, end);

  let result = "";
  for (let i = start; i < end;) {
    const first = buf[i];
    if (first < 0x80) {
      result += fromCharCode(first);
      i++;
    } else if (first < 0xe0) {
      result += fromCharCode(((first & 0x1f) << 6) | (buf[i + 1] & 0x3f));
      i += 2;
    } else if (first < 0xf0) {
      result += fromCharCode(
        ((first & 0x0f) << 12) |
        ((buf[i + 1] & 0x3f) << 6) |
        (buf[i + 2] & 0x3f),
      );
      i += 3;
    } else {
      result += String.fromCodePoint(
        ((first & 0x07) << 18) |
        ((buf[i + 1] & 0x3f) << 12) |
        ((buf[i + 2] & 0x3f) << 6) |
        (buf[i + 3] & 0x3f),
      );
      i += 4;
    }
  }
  return result;
}

const _f64I32 = new Int32Array(2);
const _f64 = new Float64Array(_f64I32.buffer);

export function readF64(i32, i32Index) {
  if (NATIVE_LITTLE_ENDIAN) {
    _f64I32[0] = i32[i32Index];
    _f64I32[1] = i32[i32Index + 1];
  } else {
    _f64I32[1] = i32[i32Index];
    _f64I32[0] = i32[i32Index + 1];
  }
  return _f64[0];
}

export const NODE_ID = Symbol("swcNodeId");

export function copyLittleEndianI32(view) {
  const i32 = new Int32Array(view.byteLength >> 2);
  for (let offset = 0; offset + 4 <= view.byteLength; offset += 4) {
    i32[offset >> 2] = view.getInt32(offset, true);
  }
  return i32;
}
"#;

const PREAMBLE: &str = r#"// generated by tasks/ast_tools, do not edit

import { createDecodeResult, emptyRecords } from "./decode-result.js";
import { buildModuleRecord } from "./module.js";
import {
  ASCII_CHARS,
  NATIVE_LITTLE_ENDIAN,
  NODE_ID,
  copyLittleEndianI32,
  decodePool,
  readF64,
  utf8Slice,
} from "./decode-runtime.js";

const NULL = -1;
const HEADER_SIZE = 40;

__ENUMS__"#;

const MODULE_STATE_AND_ARRAY_HELPERS: &str = r#"
// Active cursor state populated synchronously during decodeProgram() and cleared
// to empty TypedArrays on exit so V8 keeps invariant TypedArray/String slot maps.
const EMPTY_U8 = new Uint8Array(0);
const EMPTY_I32 = new Int32Array(0);
let bytes = EMPTY_U8;
let _i32 = EMPTY_I32;
let source = "";
let sourceBytes;
let fromTransform = false;
let sourceIsAscii = false;
let parameterSpans;
let pureCalls;
let semNodeSemantic;
let semNodesById;
let semNodeNames;
let semParentIds;
let semParent = -1;
let modDynamicImports;
let modImportMetas;
let sourceLength = 0;
let kinds = 0;
let nodeFlags = 0;
let payloadsI32 = 0;
let extraI32 = 0;
let strings = 0;
let sourceType = "module";

const str = (start, end) => start === end
  ? ""
  : start < sourceLength
    ? (sourceIsAscii ? sliceSource(start, end) : decodePool(sourceBytes, start, end))
    : decodePool(bytes, strings + start - sourceLength, strings + end - sourceLength);
const sliceSource = (start, end) => {
  if (end - start === 1) {
    const code = source.charCodeAt(start);
    if (code < 128) return ASCII_CHARS[code];
  }
  return source.slice(start, end);
};
const optionalEnum = (table, value) =>
  value === 0xff ? null : table[value];
const optionalNode = index => index === NULL ? null : node(index);
const nodeArray = (start, end) => {
  const len = end - start;
  if (len === 0) return [];
__SINGLETON__  const result = new Array(len);
  const base = extraI32 + start;
  for (let i = 0; i < len; i++) {
    result[i] = node(_i32[base + i]);
  }
  return result;
};
const nodeArrayHoles = (start, end) => {
  const len = end - start;
  if (len === 0) return [];
  const result = new Array(len);
  const base = extraI32 + start;
  for (let i = 0; i < len; i++) {
    const index = _i32[base + i];
    result[i] = index === NULL ? null : node(index);
  }
  return result;
};
const nodeArrayPair = (firstStart, firstEnd, secondStart, secondEnd) => {
  if (firstStart === firstEnd) return nodeArray(secondStart, secondEnd);
  const result = new Array(firstEnd - firstStart + secondEnd - secondStart);
  let out = 0;
  for (let i = firstStart; i < firstEnd; i++) {
    result[out++] = node(_i32[extraI32 + i]);
  }
  for (let i = secondStart; i < secondEnd; i++) {
    result[out++] = node(_i32[extraI32 + i]);
  }
  return result;
};
const nodeArrayRest = (start, end, restIndex) => {
  const len = end - start;
  const total = len + (restIndex === NULL ? 0 : 1);
  if (total === 0) return [];
  const result = new Array(total);
  const base = extraI32 + start;
  for (let i = 0; i < len; i++) {
    result[i] = node(_i32[base + i]);
  }
  if (restIndex !== NULL) result[len] = node(restIndex);
  return result;
};
const nodeArrayHolesRest = (start, end, restIndex) => {
  const len = end - start;
  const total = len + (restIndex === NULL ? 0 : 1);
  if (total === 0) return [];
  const result = new Array(total);
  const base = extraI32 + start;
  for (let i = 0; i < len; i++) {
    const index = _i32[base + i];
    result[i] = index === NULL ? null : node(index);
  }
  if (restIndex !== NULL) result[len] = node(restIndex);
  return result;
};
"#;

const JS_FORMAL_PARAMETERS_HELPER: &str = r#"function recordParameterSpan(params, index) {
  const spanI32 = 10 + (index << 1);
  const start = _i32[spanI32];
  const end = _i32[spanI32 + 1];
  if (start !== 0 || end !== 0) parameterSpans.set(params, [start, end]);
}

const formalParameters = index => {
  const payloadI32 = payloadsI32 + (index << 1);
  const restIndex = _i32[payloadI32];
  const extraId = _i32[payloadI32 + 1];
  const start = _i32[extraI32 + extraId];
  const end = _i32[extraI32 + extraId + 1];
  const len = end - start;
  const total = len + (restIndex === NULL ? 0 : 1);
  if (total === 0) {
    const empty = [];
    if (parameterSpans !== undefined) recordParameterSpan(empty, index);
    return empty;
  }
  const result = new Array(total);
  const base = extraI32 + start;
  for (let i = 0; i < len; i++) {
    result[i] = formalParameter(_i32[base + i]);
  }
  if (restIndex !== NULL) result[len] = node(restIndex);
  if (parameterSpans !== undefined) recordParameterSpan(result, index);
  return result;
};
"#;

const TS_ATTACH_TYPE_HELPER: &str = r#"function attachTypeAnnotation(target, typeAnnotation, targetId, typeAnnotationId) {
  target.typeAnnotation = typeAnnotation;
  target.end = typeAnnotation.end;
  if (semParentIds !== undefined) semParentIds[typeAnnotationId] = targetId;
}
"#;

const TS_ENUM_MEMBER_NAME_HELPER: &str = r#"function enumMemberName(node) {
  if (node.type !== "TSEnumMember") return undefined;
  const id = node.id;
  if (id.type === "Identifier" && !node.computed) return id.name;
  if (id.type === "Literal" && typeof id.value === "string") return id.value;
  if (id.type === "TemplateLiteral" && id.expressions.length === 0 && id.quasis.length === 1) {
    return id.quasis[0].value.cooked ?? undefined;
  }
  return undefined;
}
"#;

const TS_FORMAL_PARAMETERS_HELPER: &str = r#"function recordParameterSpan(params, index) {
  const spanI32 = 10 + (index << 1);
  const start = _i32[spanI32];
  const end = _i32[spanI32 + 1];
  if (start !== 0 || end !== 0) parameterSpans.set(params, [start, end]);
}

const formalParameters = (index, thisParamIndex) => {
  const payloadI32 = payloadsI32 + (index << 1);
  const restIndex = _i32[payloadI32];
  const extraId = _i32[payloadI32 + 1];
  const start = _i32[extraI32 + extraId];
  const end = _i32[extraI32 + extraId + 1];
  const len = end - start;
  const hasThis = thisParamIndex === NULL ? 0 : 1;
  const total = hasThis + len + (restIndex === NULL ? 0 : 1);
  if (total === 0) {
    const empty = [];
    if (parameterSpans !== undefined) recordParameterSpan(empty, index);
    return empty;
  }
  const result = new Array(total);
  let out = 0;
  if (hasThis !== 0) result[out++] = nodeCold(thisParamIndex);
  const base = extraI32 + start;
  for (let i = 0; i < len; i++) {
    const itemIndex = _i32[base + i];
    result[out++] = bytes[kinds + itemIndex] === __FP_KIND__
      ? formalParameter(itemIndex)
      : nodeCold(itemIndex);
  }
  if (restIndex !== NULL) result[out] = nodeHot(restIndex);
  if (parameterSpans !== undefined) recordParameterSpan(result, index);
  return result;
};
"#;

const MAPPED_NODE_PREAMBLE: &str = r#"  const spanI32 = 10 + (index << 1);
  const start = _i32[spanI32];
  const end = _i32[spanI32 + 1];
  const payloadI32 = payloadsI32 + (index << 1);
  let prevParent;
  if (semParentIds !== undefined) {
    prevParent = semParent;
    semParent = index;
  }
  let result, extraId, s, e;
  switch (HOT_KIND_MAP[bytes[kinds + index]]) {
"#;

const HOT_NODE_POSTAMBLE: &str = r#"    default:
      if (semParentIds !== undefined) semParent = prevParent;
      return nodeCold(index);
  }
  if (semNodeSemantic !== undefined) {
    const sem = semNodeSemantic[index];
    if (semParentIds !== undefined) {
      semParent = prevParent;
      if (sem !== 0 && sem >>> 30 !== 3) semNodeNames[index] = result.name;
      semNodesById[index] = result;
      semParentIds[index] = prevParent;
      result[NODE_ID] = index;
    } else if (sem !== 0) {
      semNodesById[index] = result;
      result[NODE_ID] = index;
      if (sem >>> 30 !== 3) semNodeNames[index] = result.name;
    }
  }
  return result;
"#;

const RAW_NODE_PREAMBLE: &str = r#"  const spanI32 = 10 + (index << 1);
  const start = _i32[spanI32];
  const end = _i32[spanI32 + 1];
  const payloadI32 = payloadsI32 + (index << 1);
  let prevParent;
  if (semParentIds !== undefined) {
    prevParent = semParent;
    semParent = index;
  }
  let result, extraId, s, e;
  switch (bytes[kinds + index]) {
"#;

const COLD_NODE_POSTAMBLE: &str = r#"    default: {
      const kind = bytes[kinds + index];
      if (HOT_KIND_MAP[kind] !== 0) {
        if (semParentIds !== undefined) semParent = prevParent;
        return nodeHot(index);
      }
      throw (unknownAstError = new RangeError(`Unknown AST node kind ${kind}`));
    }
  }
  if (semNodeSemantic !== undefined) {
    const sem = semNodeSemantic[index];
    if (semParentIds !== undefined) {
      semParent = prevParent;
      if (sem !== 0 && sem >>> 30 !== 3) semNodeNames[index] = result.name;
      semNodesById[index] = result;
      semParentIds[index] = prevParent;
      result[NODE_ID] = index;
    } else if (sem !== 0) {
      semNodesById[index] = result;
      result[NODE_ID] = index;
      if (sem >>> 30 !== 3) semNodeNames[index] = result.name;
    }
  }
  return result;
"#;

const TS_COLD_NODE_POSTAMBLE: &str = r#"    default: {
      const kind = bytes[kinds + index];
      if (kind < __KIND_COUNT__) {
        if (semParentIds !== undefined) semParent = prevParent;
        return nodeHot(index);
      }
      throw (unknownAstError = new RangeError(`Unknown AST node kind ${kind}`));
    }
  }
  if (semNodeSemantic !== undefined) {
    const sem = semNodeSemantic[index];
    if (semParentIds !== undefined) {
      semParent = prevParent;
      if (sem !== 0 && sem >>> 30 !== 3) semNodeNames[index] = result.name ?? enumMemberName(result);
      semNodesById[index] = result;
      semParentIds[index] = prevParent;
      result[NODE_ID] = index;
    } else if (sem !== 0) {
      semNodesById[index] = result;
      result[NODE_ID] = index;
      if (sem >>> 30 !== 3) semNodeNames[index] = result.name ?? enumMemberName(result);
    }
  }
  return result;
"#;

const DECODE_ENTRY_BODY: &str = r#"  const srcBytes = options?.sourceBytes;
  const transformed = Boolean(options?.transformed || srcBytes);
  const paramSpans = options?.metadata?.parameterSpans;
  const pureCallSet = options?.metadata?.pureCalls;
  const semMeta = options?.metadata?.semantic;
  const arrayBuffer = buffer instanceof ArrayBuffer ? buffer : buffer.buffer;
  const byteOffset = buffer.byteOffset ?? 0;
  const byteLength = buffer.byteLength;
  if (byteLength > 0x7fffffff) {
    throw new RangeError("AST buffer exceeds signed 32-bit range");
  }
  const b = new Uint8Array(arrayBuffer, byteOffset, byteLength);
  const i32 = NATIVE_LITTLE_ENDIAN && (byteOffset & 3) === 0
    ? new Int32Array(arrayBuffer, byteOffset, byteLength >> 2)
    : copyLittleEndianI32(new DataView(arrayBuffer, byteOffset, byteLength));
  const nodeCount = i32[0];
  const extraCount = i32[1];
  const stringPoolLength = i32[2] >>> 0;
  const srcLen = i32[3] >>> 0;
  if (srcLen + stringPoolLength > 0x7fffffff) {
    throw new RangeError("AST string offsets exceed signed 32-bit range");
  }
  const commentCount = i32[4];
  const diagnosticCount = i32[6];
  const programIndex = i32[7];
  const flags = i32[8];

  const kOff = HEADER_SIZE + nodeCount * 8;
  const nfOff = kOff + nodeCount;
  const pOff = (nfOff + nodeCount + 7) & ~7;
  const pI32 = pOff >> 2;
  const eOff = pOff + nodeCount * 8;
  const eI32 = eOff >> 2;
  const sOff = eOff + extraCount * 4;
  const cOff = sOff + ((stringPoolLength + 3) & ~3);
  const dOff = cOff + commentCount * 16;
  const st = ENUM_LOOKUP("SourceType",flags & 3];

  let cachedProgram;
  let collectedDynamicImports;
  let collectedImportMetas;
  const decodeProgram = () => {
    if (cachedProgram !== undefined) return cachedProgram;
    bytes = b;
    _i32 = i32;
    source = src;
    sourceBytes = srcBytes;
    fromTransform = transformed;
    sourceIsAscii = srcLen === src.length;
    parameterSpans = paramSpans;
    pureCalls = pureCallSet;
    if (semMeta !== undefined) {
      semNodeSemantic = semMeta.nodeSemantic;
      semNodesById = semMeta.nodesById;
      semNodeNames = semMeta.nodeNames;
      semParentIds = semMeta.parentIds;
      semParent = -1;
    }
    modDynamicImports = undefined;
    modImportMetas = undefined;
    sourceLength = srcLen;
    kinds = kOff;
    nodeFlags = nfOff;
    payloadsI32 = pI32;
    extraI32 = eI32;
    strings = sOff;
    sourceType = st;
    try {
      cachedProgram = nodeCold(programIndex);
      collectedDynamicImports = modDynamicImports;
      collectedImportMetas = modImportMetas;
      return cachedProgram;
    } catch (error) {
      const isUnknownAst = error === unknownAstError;
      unknownAstError = null;
      if (!(error instanceof RangeError) || isUnknownAst) {
        throw error;
      }
      semParent = -1;
      modDynamicImports = undefined;
      modImportMetas = undefined;
      node = nodeCold;
      try {
        cachedProgram = nodeCold(programIndex);
        collectedDynamicImports = modDynamicImports;
        collectedImportMetas = modImportMetas;
        return cachedProgram;
      } finally {
        node = nodeHot;
      }
    } finally {
      bytes = EMPTY_U8;
      _i32 = EMPTY_I32;
      source = "";
      sourceBytes = undefined;
      fromTransform = false;
      sourceIsAscii = false;
      parameterSpans = undefined;
      pureCalls = undefined;
      semNodeSemantic = undefined;
      semNodesById = undefined;
      semNodeNames = undefined;
      semParentIds = undefined;
      semParent = -1;
      modDynamicImports = undefined;
      modImportMetas = undefined;
    }
  };

  const decodeModule = () => {
    const program = decodeProgram();
    const dynamicImports = collectedDynamicImports;
    const importMetas = collectedImportMetas;
    collectedDynamicImports = undefined;
    collectedImportMetas = undefined;
    return buildModuleRecord(program, dynamicImports, importMetas);
  };

  const decodeComments = commentCount === 0 ? emptyRecords : () => {
    const result = new Array(commentCount);
    for (let index = 0; index < commentCount; index++) {
      const offsetI32 = (cOff + index * 16) >> 2;
      const start = i32[offsetI32];
      const end = i32[offsetI32 + 1];
      const first = src.charCodeAt(start);
      const kind = src.charCodeAt(start + 1) === 0x2a ? 1 : 0;
      const valueStart = start + (first === 0x3c ? 4 : first === 0x2d ? 3 : 2);
      const valueEnd = end - (kind === 1 ? 2 : 0);
      result[index] = {
        type: kind === 1 ? "Block" : "Line",
        value: src.slice(valueStart, valueEnd),
        start,
        end,
      };
    }
    return result;
  };

  const decodeDiagnostics = diagnosticCount === 0 ? emptyRecords : () => {
    const dv = new DataView(arrayBuffer, byteOffset, byteLength);
    let offset = dOff;
    const readU8 = () => b[offset++];
    const readU32 = () => {
      const value = dv.getUint32(offset, true);
      offset += 4;
      return value;
    };
    const readDiagnosticString = () => {
      const length = readU32();
      const value = utf8Slice.call(b, offset, offset + length);
      offset += length;
      return value;
    };
    const severities = ["error", "warning", "hint", "info"];
    const result = new Array(diagnosticCount);
    for (let index = 0; index < diagnosticCount; index++) {
      const severityValue = readU8();
      const severity = severities[severityValue];
      if (severity === undefined) {
        throw new RangeError(`Unknown diagnostic severity ${severityValue}`);
      }
      const start = readU32();
      const end = readU32();
      const message = readDiagnosticString();
      const help = readU8() === 0 ? undefined : readDiagnosticString();
      const labelCount = readU32();
      const labels = new Array(labelCount);
      for (let label = 0; label < labelCount; label++) {
        labels[label] = {
          start: readU32(),
          end: readU32(),
          message: readDiagnosticString(),
        };
      }
      result[index] = { severity, message, start, end, help, labels };
    }
    return result;
  };

  return createDecodeResult(
    decodeProgram,
    decodeComments,
    decodeDiagnostics,
    decodeModule,
  );
"#;
