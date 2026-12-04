use std::fmt::Write;

use crate::{
    output::RawOutput,
    schema::{AstStruct, AstType, FieldLocation, Schema},
};

use crate::generator::estree::{
    ENUMS, estree_field_name, estree_type, is_ts_field, ts_extra_fields,
};

const OUTPUT_DIR: &str = "npm/core-ffi3/src-js/protocol";

pub(crate) fn lazy_field_bits(
    schema: &Schema,
    is_ts: bool,
) -> std::collections::HashMap<String, std::collections::HashMap<String, u32>> {
    let mut result = std::collections::HashMap::new();
    for ty in &schema.types {
        let AstType::Struct(ast) = ty else { continue };
        if !is_ts && ast.name.starts_with("Ts") {
            continue;
        }
        if matches!(
            ast.name.as_str(),
            "FormalParameters"
                | "FormalParameter"
                | "TsIndexSignatureParameter"
                | "TsModuleDeclaration"
        ) {
            continue;
        }
        let raw_fields = extract_raw_fields(ast, schema, is_ts);
        let (_, _, _, lazy_fields) = build_lazy_spec(ast, &raw_fields, is_ts);
        let mut map = std::collections::HashMap::with_capacity(lazy_fields.len());
        for (idx, field) in lazy_fields.iter().enumerate() {
            map.insert(field.name.clone(), 1u32 << (3 + idx));
        }
        result.insert(ast.name.clone(), map);
    }
    result
}

pub fn estree_decoder(schema: &Schema) -> Vec<RawOutput> {
    let mut outputs = Vec::new();
    for (is_ts, suffix, name) in [(false, "js", "decodeJs"), (true, "ts", "decodeTs")] {
        outputs.push(RawOutput {
            path: format!("{OUTPUT_DIR}/decode-{suffix}.js"),
            content: decoder_source(schema, is_ts, name).into_bytes(),
        });
    }
    outputs
}

struct LazyField {
    name: String,
    /// Expression reading from `(a, s, payload, extraId)` where `a = s.ast`.
    read_expr: String,
    needs_extra_id: bool,
    needs_span: bool,
}

struct RawField {
    estree_name: String,
    rust_name: String,
    location: String,
    aligned_i32: bool,
    needs_extra_id: bool,
    ty_kind: RawFieldKind,
    read_expr: String,
    range: Option<(String, String)>,
}

enum RawFieldKind {
    Node,
    OptionalNode,
    List,
    Other,
}

fn find_struct<'a>(schema: &'a Schema, name: &str) -> (usize, &'a AstStruct) {
    schema
        .types
        .iter()
        .filter_map(|ty| match ty {
            AstType::Struct(ast) => Some(ast),
            _ => None,
        })
        .enumerate()
        .find(|(_, ast)| ast.name == name)
        .unwrap_or_else(|| panic!("missing AST struct {name}"))
}

fn field_loc(ast: &AstStruct, field_index: usize) -> (String, bool, bool) {
    match ast.layout.fields[field_index] {
        FieldLocation::Payload { offset, .. } => {
            (format!("payload + {offset}"), offset % 4 == 0, false)
        }
        FieldLocation::Extra { index } => {
            (format!("a.extra + (extraId + {index}) * 4"), true, true)
        }
        FieldLocation::Flags { .. } => {
            unreachable!("flags field should be handled before field_loc")
        }
    }
}

fn read_i32(location: &str, aligned: bool) -> String {
    if aligned {
        format!("a.i32[({location}) >> 2]")
    } else {
        format!("a.dv.getInt32({location}, true)")
    }
}

fn read_u32(location: &str, aligned: bool) -> String {
    if aligned {
        format!("({} >>> 0)", read_i32(location, true))
    } else {
        format!("a.dv.getUint32({location}, true)")
    }
}

fn extract_raw_fields(ast: &AstStruct, schema: &Schema, is_ts: bool) -> Vec<RawField> {
    let mut fields = Vec::new();
    for (field_index, field) in ast.fields.iter().enumerate() {
        if field.attrs.estree_skip {
            continue;
        }
        let field_ty = &schema.types[field.type_id];
        if let FieldLocation::Flags { shift, mask } = ast.layout.fields[field_index] {
            let raw = if shift == 0 {
                format!("(a.bytes[a.nodeFlags + s.id] & {mask})")
            } else {
                format!("((a.bytes[a.nodeFlags + s.id] >> {shift}) & {mask})")
            };
            let read_expr = match field_ty {
                AstType::Primitive(p) if p.name == "bool" => format!("{raw} !== 0"),
                AstType::Primitive(p) => format!("enumValue(\"{}\", {raw})", p.name),
                _ => unreachable!("unexpected flags field type"),
            };
            fields.push(RawField {
                estree_name: estree_field_name(&ast.name, &field.name),
                rust_name: field.name.clone(),
                location: String::new(),
                aligned_i32: false,
                needs_extra_id: false,
                ty_kind: RawFieldKind::Other,
                read_expr,
                range: None,
            });
            continue;
        }
        let (location, aligned_i32, needs_extra_id) = field_loc(ast, field_index);
        let ty_kind = match field_ty {
            AstType::Struct(_) | AstType::Enum(_) => RawFieldKind::Node,
            AstType::Option(opt) => match &schema.types[opt.inner_type_id] {
                AstType::Struct(_) | AstType::Enum(_) => RawFieldKind::OptionalNode,
                _ => RawFieldKind::Other,
            },
            AstType::SubRange(_) => RawFieldKind::List,
            _ => RawFieldKind::Other,
        };
        let read_expr = match (ast.name.as_str(), field.name.as_str()) {
            (
                "IdentifierReference"
                | "BindingIdentifier"
                | "IdentifierName"
                | "LabelIdentifier"
                | "PrivateIdentifier"
                | "JsxIdentifier",
                "name",
            ) => {
                let name_start = read_i32(&location, aligned_i32);
                let name_end = read_i32(&format!("{location} + 4"), aligned_i32);
                let span_start = if ast.name == "PrivateIdentifier" {
                    "start + 1"
                } else {
                    "start"
                };
                format!(
                    "{name_start} < a.sourceLength ? a.source.slice({span_start}, end) : readStr(a, {name_start}, {name_end})"
                )
            }
            ("StringLiteral", "value")
            | ("TemplateElement", "cooked")
            | ("Directive", "value")
            | ("Hashbang", "value")
            | ("JsxText", "value") => {
                let value_start = read_i32(&location, aligned_i32);
                let value_end = read_i32(&format!("{location} + 4"), aligned_i32);
                let (slice_start, slice_end) = match ast.name.as_str() {
                    "StringLiteral" => ("start + 1", "end - 1"),
                    "Directive" => ("exprStart + 1", "exprEnd - 1"),
                    "Hashbang" => ("start + 2", "end"),
                    _ => ("start", "end"),
                };
                format!(
                    "{value_start} === {value_end} ? \"\" : {value_start} < a.sourceLength ? a.source.slice({slice_start}, {slice_end}) : readStr(a, {value_start}, {value_end})"
                )
            }
            ("TemplateElement", "raw") if !is_ts => {
                r#"a.source.slice(start, end).replace(/\r\n?/g, "\n")"#.into()
            }
            ("StringLiteral" | "NumericLiteral" | "TemplateElement", "raw") => {
                "a.source.slice(start, end)".into()
            }
            ("BigIntLiteral", "raw") => "a.source.slice(start, end - 1)".into(),
            ("RegExpLiteral", "pattern") => "a.source.slice(start + 1, separator)".into(),
            ("RegExpLiteral", "flags") => "a.source.slice(separator + 1, end)".into(),
            _ => read_expression(field_ty, schema, &location, aligned_i32),
        };
        let range = matches!(field_ty, AstType::SubRange(_)).then(|| {
            (
                read_i32(&location, aligned_i32),
                read_i32(&format!("{location} + 4"), aligned_i32),
            )
        });
        fields.push(RawField {
            estree_name: estree_field_name(&ast.name, &field.name),
            rust_name: field.name.clone(),
            location,
            aligned_i32,
            needs_extra_id,
            ty_kind,
            read_expr,
            range,
        });
    }
    fields
}

fn read_expression(ty: &AstType, schema: &Schema, location: &str, aligned_i32: bool) -> String {
    match ty {
        AstType::Struct(_) | AstType::Enum(_) => {
            format!("a.hydrate({})", read_i32(location, aligned_i32))
        }
        AstType::SubRange(range) => {
            let inner = &schema.types[range.inner_type_id];
            let holes = matches!(inner, AstType::Option(_));
            let start = read_i32(location, aligned_i32);
            let end = read_i32(&format!("{location} + 4"), aligned_i32);
            format!("readList(a, s, {start}, {end}, {holes})")
        }
        AstType::Option(option) => match &schema.types[option.inner_type_id] {
            AstType::Struct(_) | AstType::Enum(_) => {
                format!("readOptNode(a, {})", read_i32(location, aligned_i32))
            }
            AstType::Primitive(primitive) if primitive.name == "ImportPhase" => {
                format!("optionalEnum(\"ImportPhase\", a.dv.getUint8({location}))")
            }
            AstType::Primitive(primitive) if matches!(primitive.name, "ScopeId" | "SymbolId") => {
                "undefined".into()
            }
            AstType::Primitive(primitive) if primitive.name == "Span" => {
                let start = read_i32(location, aligned_i32);
                let end = read_i32(&format!("{location} + 4"), aligned_i32);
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
            "bool" => format!("a.dv.getUint8({location}) !== 0"),
            "u8" => format!("a.dv.getUint8({location})"),
            "i8" => format!("a.dv.getInt8({location})"),
            "u16" => format!("a.dv.getUint16({location}, true)"),
            "i16" => format!("a.dv.getInt16({location}, true)"),
            "u32" => read_u32(location, aligned_i32),
            "i32" => format!("a.dv.getInt32({location}, true)"),
            "f64" => format!("a.dv.getFloat64({location}, true)"),
            "Span" => {
                let start = read_i32(location, aligned_i32);
                let end = read_i32(&format!("{location} + 4"), aligned_i32);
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
                format!("enumValue(\"{name}\", a.dv.getUint8({location}))")
            }
            name => panic!("unsupported primitive decoder type: {name}"),
        },
    }
}

fn find_raw<'a>(fields: &'a [RawField], estree_name: &str) -> &'a RawField {
    fields
        .iter()
        .find(|f| f.estree_name == estree_name)
        .unwrap_or_else(|| panic!("missing field {estree_name}"))
}

fn find_raw_rust<'a>(fields: &'a [RawField], rust_name: &str) -> &'a RawField {
    fields
        .iter()
        .find(|f| f.rust_name == rust_name)
        .unwrap_or_else(|| panic!("missing rust field {rust_name}"))
}

fn extra_offset_expr(ast: &AstStruct) -> String {
    let offset = ast
        .layout
        .extra_start_offset()
        .unwrap_or_else(|| panic!("{} missing extra start offset", ast.name));
    format!("const extraId = a.i32[(payload + {offset}) >> 2];")
}

fn write_node_class(
    output: &mut String,
    class_name: &str,
    ast: &AstStruct,
    type_expr: &str,
    start_custom: Option<&str>,
    end_custom: Option<&str>,
    fields: &[LazyField],
) {
    let total_slots = 3 + fields.len();
    assert!(
        total_slots <= 30,
        "too many fields ({total_slots}) on {} for 31-bit bitmask",
        ast.name
    );
    let static_type = type_expr.starts_with('"');
    let uses_type_override = !static_type && type_expr.contains("s.typeOverride");
    writeln!(output, "class {class_name} extends LazyNodeBase {{").unwrap();
    if !fields.is_empty() || !static_type {
        writeln!(output, "  constructor(ast, id, kind, typeOverride) {{").unwrap();
        writeln!(output, "    super(ast, id, kind);").unwrap();
        if uses_type_override {
            writeln!(output, "    this._typeOverride = typeOverride;").unwrap();
        }
        if !static_type {
            writeln!(output, "    this._f0 = undefined;").unwrap();
        }
        for idx in 0..fields.len() {
            writeln!(output, "    this._f{} = undefined;", 3 + idx).unwrap();
        }
        writeln!(output, "  }}").unwrap();
    }
    // slot 0 (bit 1): type
    if static_type {
        writeln!(
            output,
            "  get type() {{ return (this._loaded & 1) !== 0 ? this._ast.typeOverrides.get(this) : {type_expr}; }}"
        )
        .unwrap();
        writeln!(
            output,
            "  set type(v) {{ let m = this._ast.typeOverrides; if (m === null) m = this._ast.typeOverrides = new Map(); m.set(this, v); this._loaded |= 1; markDirty(this, 1); }}"
        )
        .unwrap();
    } else {
        let extra_line = if type_expr.contains("extraId") {
            format!(" {} ", extra_offset_expr(ast))
        } else {
            String::new()
        };
        let expr = type_expr
            .replace("s.typeOverride", "this._typeOverride")
            .replace("s.id", "this._id");
        writeln!(
            output,
            "  get type() {{ if ((this._loaded & 1) === 0) {{ const a = this._ast; const payload = a.payloads + this._id * 8;{extra_line} this._f0 = {expr}; this._loaded |= 1; }} return this._f0; }}"
        )
        .unwrap();
        writeln!(
            output,
            "  set type(v) {{ this._f0 = v; this._loaded |= 1; markDirty(this, 1); }}"
        )
        .unwrap();
    }

    // slot 1 (bit 2): start (only override if custom)
    if let Some(expr) = start_custom {
        let extra_line = if expr.contains("extraId") {
            format!(" {} ", extra_offset_expr(ast))
        } else {
            String::new()
        };
        let expr = expr.replace("s.id", "this._id");
        writeln!(
            output,
            "  get start() {{ if ((this._loaded & 2) === 0) {{ const a = this._ast; const payload = a.payloads + this._id * 8;{extra_line} this._f1 = {expr}; this._loaded |= 2; }} return this._f1; }}"
        )
        .unwrap();
        writeln!(
            output,
            "  set start(v) {{ this._f1 = v; this._loaded |= 2; markDirty(this, 2); }}"
        )
        .unwrap();
    }

    // slot 2 (bit 4): end (only override if custom)
    if let Some(expr) = end_custom {
        let extra_line = if expr.contains("extraId") {
            format!(" {} ", extra_offset_expr(ast))
        } else {
            String::new()
        };
        let expr = expr.replace("s.id", "this._id");
        writeln!(
            output,
            "  get end() {{ if ((this._loaded & 4) === 0) {{ const a = this._ast; const payload = a.payloads + this._id * 8;{extra_line} this._f2 = {expr}; this._loaded |= 4; }} return this._f2; }}"
        )
        .unwrap();
        writeln!(
            output,
            "  set end(v) {{ this._f2 = v; this._loaded |= 4; markDirty(this, 4); }}"
        )
        .unwrap();
    }

    // remaining fields
    for (idx, field) in fields.iter().enumerate() {
        let slot = 3 + idx;
        let bit = 1u32 << slot;
        let prop_key = &field.name;
        let mut prelude = String::new();
        if field.read_expr.contains("payload") || field.needs_extra_id {
            prelude.push_str("const payload = a.payloads + this._id * 8; ");
        }
        if field.needs_extra_id {
            prelude.push_str(&extra_offset_expr(ast));
            prelude.push(' ');
        }
        if field.needs_span {
            prelude.push_str("const _sp = (a.spans + this._id * 8) >> 2; const start = a.i32[_sp]; const end = a.i32[_sp + 1]; ");
        }
        let expr = field
            .read_expr
            .replace("s.id", "this._id")
            .replace("readList(a, s,", "readList(a, this,")
            .replace("readListPair(a, s,", "readListPair(a, this,")
            .replace("readListWithRest(a, s,", "readListWithRest(a, this,")
            .replace("readParams(a, s,", "readParams(a, this,")
            .replace("a.trackList(s,", "a.trackList(this,")
            .replace("makeTrackedPair(s,", "makeTrackedPair(this,")
            .replace(".owner = s;", "._owner = this;");
        writeln!(
            output,
            "  get {prop_key}() {{ if ((this._loaded & {bit}) === 0) {{ const a = this._ast; {prelude}this._f{slot} = {expr}; this._loaded |= {bit}; }} return this._f{slot}; }}"
        )
        .unwrap();
        writeln!(
            output,
            "  set {prop_key}(v) {{ this._f{slot} = v; this._loaded |= {bit}; markDirty(this, {bit}); }}"
        )
        .unwrap();
    }
    // toJSON for JSON.stringify compatibility
    write!(
        output,
        "  toJSON() {{ return {{ type: this.type, start: this.start, end: this.end"
    )
    .unwrap();
    for field in fields {
        write!(output, ", {k}: this.{k}", k = field.name).unwrap();
    }
    writeln!(output, " }}; }}").unwrap();
    writeln!(output, "}}").unwrap();
}

fn lazy_field_from_raw(raw: &RawField) -> LazyField {
    let needs_span = raw.read_expr.contains("start") || raw.read_expr.contains("end");
    LazyField {
        name: raw.estree_name.clone(),
        read_expr: raw.read_expr.clone(),
        needs_extra_id: raw.needs_extra_id,
        needs_span,
    }
}

fn lazy_extra_field(name: &str, value: &str) -> LazyField {
    let read_expr = if value == "[]" {
        "a.trackList(s, [], EMPTY_IDS)".to_string()
    } else {
        value.to_string()
    };
    LazyField {
        name: name.to_string(),
        read_expr,
        needs_extra_id: false,
        needs_span: false,
    }
}

fn decoder_source(schema: &Schema, is_ts: bool, fn_name: &str) -> String {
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
    let mut enums = String::from("const ENUMS = Object.freeze([\n");
    for (name, values) in &decoder_enums {
        writeln!(enums, "  [{}], // {name}", values.join(", ")).unwrap();
    }
    enums.push_str("]);");

    let (_, fp_struct) = find_struct(schema, "FormalParameters");
    let fp_items_idx = fp_struct
        .fields
        .iter()
        .position(|f| f.name == "items")
        .unwrap();
    let fp_rest_idx = fp_struct
        .fields
        .iter()
        .position(|f| f.name == "rest")
        .unwrap();
    let (fp_items_loc, fp_items_aligned, fp_items_extra) = field_loc(fp_struct, fp_items_idx);
    let (fp_rest_loc, fp_rest_aligned, fp_rest_extra) = field_loc(fp_struct, fp_rest_idx);
    let fp_extra_line = if fp_items_extra || fp_rest_extra {
        extra_offset_expr(fp_struct)
    } else {
        String::new()
    };
    let fp_items_start = read_i32(&fp_items_loc, fp_items_aligned);
    let fp_items_end = read_i32(&format!("{fp_items_loc} + 4"), fp_items_aligned);
    let fp_rest_expr = read_i32(&fp_rest_loc, fp_rest_aligned);

    let structs: Vec<(usize, &AstStruct)> = schema
        .types
        .iter()
        .filter_map(|ty| match ty {
            AstType::Struct(ast) => Some(ast),
            _ => None,
        })
        .enumerate()
        .collect();

    output.push_str(&PREAMBLE.replace("__ENUMS__", &enums));
    output.push_str(
        &LAZY_HELPERS
            .replace("__FP_EXTRA__", &fp_extra_line)
            .replace("__FP_ITEMS_START__", &fp_items_start)
            .replace("__FP_ITEMS_END__", &fp_items_end)
            .replace("__FP_REST__", &fp_rest_expr),
    );

    // Emit STATIC_TYPES table for O(1) numeric nodeType() lookup, plus DYNAMIC_TYPES for
    // the few kinds whose ESTree type depends on flags/children so walker can still skip them.
    let mut static_types = String::from("const STATIC_TYPES = [\n");
    let mut dynamic_types_entries = Vec::new();
    for &(kind, ast) in &structs {
        let st = match ast.name.as_str() {
            "Function" => {
                dynamic_types_entries.push(format!(
                    "{kind}: [\"FunctionDeclaration\", \"FunctionExpression\"]"
                ));
                "null".to_string()
            }
            "TsFunction" => {
                dynamic_types_entries.push(format!(
                    "{kind}: [\"TSDeclareFunction\", \"TSEmptyBodyFunctionExpression\"]"
                ));
                "null".to_string()
            }
            "Class" => {
                dynamic_types_entries.push(format!(
                    "{kind}: [\"ClassDeclaration\", \"ClassExpression\"]"
                ));
                "null".to_string()
            }
            "MethodDefinition" => {
                if is_ts {
                    dynamic_types_entries.push(format!(
                        "{kind}: [\"MethodDefinition\", \"TSAbstractMethodDefinition\"]"
                    ));
                } else {
                    dynamic_types_entries.push(format!("{kind}: [\"MethodDefinition\"]"));
                }
                "null".to_string()
            }
            "TsMethodDefinition" => {
                dynamic_types_entries.push(format!(
                    "{kind}: [\"MethodDefinition\", \"TSAbstractMethodDefinition\"]"
                ));
                "null".to_string()
            }
            "PropertyDefinition" => {
                if is_ts {
                    dynamic_types_entries.push(format!("{kind}: [\"PropertyDefinition\", \"AccessorProperty\", \"TSAbstractPropertyDefinition\", \"TSAbstractAccessorProperty\"]"));
                } else {
                    dynamic_types_entries.push(format!(
                        "{kind}: [\"PropertyDefinition\", \"AccessorProperty\"]"
                    ));
                }
                "null".to_string()
            }
            "FormalParameter" => {
                dynamic_types_entries.push(format!("{kind}: [\"AssignmentPattern\", \"Identifier\", \"ArrayPattern\", \"ObjectPattern\"]"));
                "null".to_string()
            }
            "FormalParameters" => {
                dynamic_types_entries.push(format!("{kind}: []"));
                "null".to_string()
            }
            "TsIndexSignatureParameter" => {
                dynamic_types_entries.push(format!("{kind}: [\"Identifier\"]"));
                "null".to_string()
            }
            "FunctionBody" => "\"BlockStatement\"".into(),
            "TsModuleBlock" => "\"TSModuleBlock\"".into(),
            "Directive" => "\"ExpressionStatement\"".into(),
            "StringLiteral" | "NumericLiteral" | "BigIntLiteral" | "BooleanLiteral"
            | "NullLiteral" | "RegExpLiteral" => "\"Literal\"".into(),
            "BindingProperty" => "\"Property\"".into(),
            "TsGlobalDeclaration" => "\"TSModuleDeclaration\"".into(),
            "TsThisParameter" => "\"Identifier\"".into(),
            name => format!("\"{}\"", estree_type(name)),
        };
        writeln!(static_types, "  {st}, // {}", ast.name).unwrap();
    }
    static_types.push_str("];\n");
    writeln!(
        static_types,
        "const DYNAMIC_TYPES = {{ {} }};\n",
        dynamic_types_entries.join(", ")
    )
    .unwrap();
    output.push_str(&static_types);

    // Generate per-kind classes, KIND_CTORS table, and KIND_CHILDREN table.
    let mut hydrate_cases = String::new();
    let mut kind_ctor_entries = vec!["null".to_string(); structs.len()];
    let mut kind_child_fns = String::new();
    let mut kind_child_entries = vec!["null".to_string(); structs.len()];
    let mut kind_child_masks = vec![0u32; structs.len()];
    let mut kind_list_masks = vec![0u32; structs.len()];
    let mut kind_field_bits = vec!["null".to_string(); structs.len()];
    let mut dynamic_type_cases = String::new();

    for &(kind, ast) in &structs {
        if !is_ts && ast.name.starts_with("Ts") {
            continue;
        }
        let raw_fields = extract_raw_fields(ast, schema, is_ts);
        let name = ast.name.as_str();

        // Emit dynamic nodeType case if needed.
        write_dynamic_type_case(&mut dynamic_type_cases, kind, ast, &raw_fields, is_ts);
        // Emit per-kind numeric child visitor function (or null for leaves / false for fallback).
        kind_child_entries[kind] =
            write_kind_child_fn(&mut kind_child_fns, kind, ast, &raw_fields, schema, is_ts);

        match name {
            "FormalParameters" => {
                // Internal container read via readParams; never exposed directly.
                continue;
            }
            "FormalParameter" => {
                let pat = find_raw(&raw_fields, "pattern");
                let init = find_raw(&raw_fields, "initializer");
                let opt = find_raw(&raw_fields, "optional");
                let ann = find_raw(&raw_fields, "typeAnnotation");
                let decs = find_raw(&raw_fields, "decorators");
                let extra_line = if pat.needs_extra_id
                    || init.needs_extra_id
                    || opt.needs_extra_id
                    || ann.needs_extra_id
                    || decs.needs_extra_id
                {
                    extra_offset_expr(ast)
                } else {
                    String::new()
                };
                let pat_id_expr = read_i32(&pat.location, pat.aligned_i32);
                let init_id_expr = read_i32(&init.location, init.aligned_i32);

                // Descriptor table for AssignmentPattern (when initializer !== NULL).
                let mut assign_fields = vec![
                    LazyField {
                        name: "left".into(),
                        read_expr: if is_ts {
                            format!(
                                "(() => {{ const _l = a.hydrate({pat_id_expr}); _l[LAZY_NODE].owner = s; const _ta = {}; const _opt = {}; beginInit(); _l.optional = _opt; _l.typeAnnotation = _ta; _l.end = _ta?.end ?? (_opt ? _l.end + 1 : _l.end); endInit(); return _l; }})()",
                                ann.read_expr, opt.read_expr
                            )
                        } else {
                            format!(
                                "(() => {{ const _l = a.hydrate({pat_id_expr}); _l[LAZY_NODE].owner = s; return _l; }})()"
                            )
                        },
                        needs_extra_id: pat.needs_extra_id
                            || (is_ts && (ann.needs_extra_id || opt.needs_extra_id)),
                        needs_span: false,
                    },
                    LazyField {
                        name: "right".into(),
                        read_expr: init.read_expr.clone(),
                        needs_extra_id: init.needs_extra_id,
                        needs_span: false,
                    },
                ];
                if is_ts {
                    assign_fields.push(lazy_field_from_raw(decs));
                    assign_fields.push(lazy_extra_field("optional", "false"));
                    assign_fields.push(lazy_extra_field("typeAnnotation", "null"));
                }
                write_node_class(
                    &mut output,
                    "Node_FormalParameterAssign",
                    ast,
                    "\"AssignmentPattern\"",
                    Some("this.left.start"),
                    None,
                    &assign_fields,
                );

                writeln!(hydrate_cases, "      case {kind}: {{").unwrap();
                if !extra_line.is_empty() {
                    writeln!(hydrate_cases, "        {extra_line}").unwrap();
                }
                writeln!(hydrate_cases, "        const initId = {init_id_expr};").unwrap();
                writeln!(hydrate_cases, "        if (initId !== NULL) {{").unwrap();
                writeln!(
                    hydrate_cases,
                    "          return makeNode(Node_FormalParameterAssign, a, index, {kind}, undefined);"
                )
                .unwrap();
                writeln!(hydrate_cases, "        }}").unwrap();
                writeln!(
                    hydrate_cases,
                    "        const pat = a.hydrate({pat_id_expr});"
                )
                .unwrap();
                writeln!(
                    hydrate_cases,
                    "        const fpState = new LazyWrapperState(a, index, {kind}, pat);"
                )
                .unwrap();
                writeln!(hydrate_cases, "        pat._owner = fpState;").unwrap();
                writeln!(
                    hydrate_cases,
                    "        const _end = a.i32[((a.spans + index * 8) >> 2) + 1];"
                )
                .unwrap();
                if is_ts {
                    writeln!(hydrate_cases, "        const _opt = {};", opt.read_expr).unwrap();
                    writeln!(hydrate_cases, "        const _ta = {};", ann.read_expr).unwrap();
                    writeln!(
                        hydrate_cases,
                        "        const _decs = {};",
                        decs.read_expr
                            .replace("readList(a, s,", "readList(a, fpState,")
                    )
                    .unwrap();
                    writeln!(hydrate_cases, "        beginInit();").unwrap();
                    writeln!(hydrate_cases, "        pat.optional = _opt;").unwrap();
                    writeln!(hydrate_cases, "        pat.typeAnnotation = _ta;").unwrap();
                    writeln!(hydrate_cases, "        pat.end = _end;").unwrap();
                    writeln!(hydrate_cases, "        pat.decorators = _decs;").unwrap();
                    writeln!(hydrate_cases, "        endInit();").unwrap();
                } else {
                    writeln!(hydrate_cases, "        beginInit();").unwrap();
                    writeln!(hydrate_cases, "        pat.end = _end;").unwrap();
                    writeln!(hydrate_cases, "        endInit();").unwrap();
                }
                writeln!(hydrate_cases, "        a.setCached(index, pat);").unwrap();
                writeln!(hydrate_cases, "        a.hydratedCount++;").unwrap();
                writeln!(hydrate_cases, "        return pat;").unwrap();
                writeln!(hydrate_cases, "      }}").unwrap();
            }
            "TsIndexSignatureParameter" => {
                let name_f = find_raw(&raw_fields, "name");
                let ann = find_raw(&raw_fields, "typeAnnotation");
                let name_id_expr = read_i32(&name_f.location, name_f.aligned_i32);
                let extra_line = if name_f.needs_extra_id || ann.needs_extra_id {
                    extra_offset_expr(ast)
                } else {
                    String::new()
                };
                writeln!(hydrate_cases, "      case {kind}: {{").unwrap();
                if !extra_line.is_empty() {
                    writeln!(hydrate_cases, "        {extra_line}").unwrap();
                }
                writeln!(
                    hydrate_cases,
                    "        const n = a.hydrate({name_id_expr});"
                )
                .unwrap();
                writeln!(
                    hydrate_cases,
                    "        const pState = new LazyWrapperState(a, index, {kind}, n);"
                )
                .unwrap();
                writeln!(hydrate_cases, "        n._owner = pState;").unwrap();
                writeln!(
                    hydrate_cases,
                    "        const _sp = (a.spans + index * 8) >> 2;"
                )
                .unwrap();
                writeln!(hydrate_cases, "        const _ta = {};", ann.read_expr).unwrap();
                writeln!(hydrate_cases, "        beginInit();").unwrap();
                writeln!(hydrate_cases, "        n.start = a.i32[_sp];").unwrap();
                writeln!(hydrate_cases, "        n.end = a.i32[_sp + 1];").unwrap();
                writeln!(hydrate_cases, "        n.typeAnnotation = _ta;").unwrap();
                writeln!(hydrate_cases, "        endInit();").unwrap();
                writeln!(hydrate_cases, "        a.setCached(index, n);").unwrap();
                writeln!(hydrate_cases, "        a.hydratedCount++;").unwrap();
                writeln!(hydrate_cases, "        return n;").unwrap();
                writeln!(hydrate_cases, "      }}").unwrap();
            }
            "TsModuleDeclaration" => {
                let id_f = find_raw(&raw_fields, "id");
                let kind_f = find_raw(&raw_fields, "kind");
                let decl_f = find_raw(&raw_fields, "declare");
                let body_f = find_raw(&raw_fields, "body");
                let attr_f = find_raw(&raw_fields, "attributes");
                let body_id_expr = read_i32(&body_f.location, body_f.aligned_i32);
                let attr_id_expr = read_i32(&attr_f.location, attr_f.aligned_i32);

                for mask in 0..4usize {
                    let mut fields = vec![
                        lazy_field_from_raw(id_f),
                        lazy_field_from_raw(kind_f),
                        lazy_field_from_raw(decl_f),
                        lazy_extra_field("global", "false"),
                    ];
                    if (mask & 1) != 0 {
                        fields.push(lazy_field_from_raw(body_f));
                    }
                    if (mask & 2) != 0 {
                        fields.push(lazy_field_from_raw(attr_f));
                    }
                    write_node_class(
                        &mut output,
                        &format!("Node_TsModuleDeclaration_{mask}"),
                        ast,
                        "\"TSModuleDeclaration\"",
                        None,
                        None,
                        &fields,
                    );
                }
                let extra_line = if body_f.needs_extra_id || attr_f.needs_extra_id {
                    extra_offset_expr(ast)
                } else {
                    String::new()
                };
                writeln!(hydrate_cases, "      case {kind}: {{").unwrap();
                if !extra_line.is_empty() {
                    writeln!(hydrate_cases, "        {extra_line}").unwrap();
                }
                writeln!(
                    hydrate_cases,
                    "        const _m = ({body_id_expr} !== NULL ? 1 : 0) | ({attr_id_expr} !== NULL ? 2 : 0);"
                )
                .unwrap();
                writeln!(
                    hydrate_cases,
                    "        if (_m === 0) return makeNode(Node_TsModuleDeclaration_0, a, index, {kind}, undefined);"
                )
                .unwrap();
                writeln!(
                    hydrate_cases,
                    "        if (_m === 1) return makeNode(Node_TsModuleDeclaration_1, a, index, {kind}, undefined);"
                )
                .unwrap();
                writeln!(
                    hydrate_cases,
                    "        if (_m === 2) return makeNode(Node_TsModuleDeclaration_2, a, index, {kind}, undefined);"
                )
                .unwrap();
                writeln!(
                    hydrate_cases,
                    "        return makeNode(Node_TsModuleDeclaration_3, a, index, {kind}, undefined);"
                )
                .unwrap();
                writeln!(hydrate_cases, "      }}").unwrap();
            }
            _ => {
                let (type_expr, start_custom, end_custom, lazy_fields) =
                    build_lazy_spec(ast, &raw_fields, is_ts);
                let mut child_mask = 0u32;
                let mut list_mask = 0u32;
                let mut bit_entries = Vec::new();
                for (idx, field) in lazy_fields.iter().enumerate() {
                    let bit = 1u32 << (3 + idx);
                    let is_list = field.read_expr.contains("readList")
                        || field.read_expr.contains("readParams");
                    let is_node = field.read_expr.contains("a.hydrate(")
                        || field.read_expr.contains("readOptNode(");
                    if is_list {
                        child_mask |= bit;
                        list_mask |= bit;
                        bit_entries.push(format!("{}: {bit}", field.name));
                    } else if is_node {
                        child_mask |= bit;
                        bit_entries.push(format!("{}: {bit}", field.name));
                    }
                }
                kind_child_masks[kind] = child_mask;
                kind_list_masks[kind] = list_mask;
                if !bit_entries.is_empty() {
                    kind_field_bits[kind] = format!("{{ {} }}", bit_entries.join(", "));
                }
                let class_var = format!("Node_{name}");
                write_node_class(
                    &mut output,
                    &class_var,
                    ast,
                    &type_expr,
                    start_custom.as_deref(),
                    end_custom.as_deref(),
                    &lazy_fields,
                );
                kind_ctor_entries[kind] = class_var;
            }
        }
    }

    // Emit module-level nodeType, KIND_CHILDREN, hydrateNode.
    let dynamic_type_cases = dynamic_type_cases.replace("s.id", "index");
    let kind_child_fns = kind_child_fns.replace("s.id", "index");
    let hydrate_cases = hydrate_cases.replace("s.id", "index");
    writeln!(
        output,
        "function nodeType(a, index, typeOverride) {{\n  const kind = a.bytes[a.kinds + index];\n  const st = STATIC_TYPES[kind];\n  if (st !== null) return st;\n  const payload = a.payloads + index * 8;\n  switch (kind) {{\n{dynamic_type_cases}    default: throw new RangeError(`Unknown AST node kind ${{kind}}`);\n  }}\n}}\n"
    )
    .unwrap();

    output.push_str(&kind_child_fns);
    writeln!(
        output,
        "const KIND_CHILDREN = [\n  {}\n];\n",
        kind_child_entries.join(",\n  ")
    )
    .unwrap();
    writeln!(
        output,
        "const KIND_CHILD_MASK = new Uint32Array([\n  {}\n]);\n",
        kind_child_masks
            .iter()
            .map(|m| m.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    )
    .unwrap();
    writeln!(
        output,
        "const KIND_LIST_MASK = new Uint32Array([\n  {}\n]);\n",
        kind_list_masks
            .iter()
            .map(|m| m.to_string())
            .collect::<Vec<_>>()
            .join(", ")
    )
    .unwrap();
    writeln!(
        output,
        "const KIND_FIELD_BITS = [\n  {}\n];\n",
        kind_field_bits.join(",\n  ")
    )
    .unwrap();

    // Emit KIND_CHILD_KINDS: direct child struct kind adjacency for static subtree pruning.
    let mut struct_kind_by_type_id = std::collections::HashMap::new();
    for (type_id, ty) in schema.types.iter_enumerated() {
        if let AstType::Struct(ast) = ty {
            let kind = structs
                .iter()
                .position(|(_, s)| s.name == ast.name)
                .unwrap();
            struct_kind_by_type_id.insert(type_id, kind);
        }
    }
    fn collect_type_kinds(
        type_id: crate::schema::TypeId,
        schema: &Schema,
        struct_kind_by_type_id: &std::collections::HashMap<crate::schema::TypeId, usize>,
        out: &mut std::collections::BTreeSet<usize>,
        seen_enums: &mut std::collections::HashSet<crate::schema::TypeId>,
    ) {
        match &schema.types[type_id] {
            AstType::Struct(_) => {
                if let Some(&k) = struct_kind_by_type_id.get(&type_id) {
                    out.insert(k);
                }
            }
            AstType::Option(opt) => {
                collect_type_kinds(
                    opt.inner_type_id,
                    schema,
                    struct_kind_by_type_id,
                    out,
                    seen_enums,
                );
            }
            AstType::SubRange(sr) => {
                collect_type_kinds(
                    sr.inner_type_id,
                    schema,
                    struct_kind_by_type_id,
                    out,
                    seen_enums,
                );
            }
            AstType::Enum(e) => {
                if seen_enums.insert(type_id) {
                    for v in &e.variants {
                        if let Some(tid) = v.type_id {
                            collect_type_kinds(
                                tid,
                                schema,
                                struct_kind_by_type_id,
                                out,
                                seen_enums,
                            );
                        }
                    }
                }
            }
            AstType::Primitive(_) => {}
        }
    }
    let mut kind_child_kinds = vec!["null".to_string(); structs.len()];
    for &(kind, ast) in &structs {
        if !is_ts && ast.name.starts_with("Ts") {
            continue;
        }
        let mut child_kinds = std::collections::BTreeSet::new();
        let mut seen_enums = std::collections::HashSet::new();
        for field in &ast.fields {
            if field.attrs.estree_skip {
                continue;
            }
            if !is_ts && is_ts_field(&ast.name, &field.name) {
                continue;
            }
            collect_type_kinds(
                field.type_id,
                schema,
                &struct_kind_by_type_id,
                &mut child_kinds,
                &mut seen_enums,
            );
        }
        if !child_kinds.is_empty() {
            kind_child_kinds[kind] = format!(
                "[{}]",
                child_kinds
                    .iter()
                    .map(|k| k.to_string())
                    .collect::<Vec<_>>()
                    .join(", ")
            );
        }
    }
    writeln!(
        output,
        "const KIND_CHILD_KINDS = [\n  {}\n];\n",
        kind_child_kinds.join(",\n  ")
    )
    .unwrap();

    writeln!(
        output,
        "const KIND_CTORS = [\n  {}\n];\n",
        kind_ctor_entries.join(",\n  ")
    )
    .unwrap();

    writeln!(
        output,
        "function hydrateNode(a, index, typeOverride) {{\n  const ci = index >> 10;\n  let chunk = a.cache[ci];\n  if (chunk !== undefined) {{\n    const cached = chunk[index & 1023];\n    if (cached !== undefined) return cached;\n  }}\n  const kind = a.bytes[a.kinds + index];\n  const Ctor = KIND_CTORS[kind];\n  if (Ctor !== null) {{\n    const obj = new Ctor(a, index, kind, typeOverride);\n    if (chunk === undefined) {{\n      chunk = new Array(1024);\n      a.cache[ci] = chunk;\n    }}\n    chunk[index & 1023] = obj;\n    a.hydratedCount++;\n    return obj;\n  }}\n  const payload = a.payloads + index * 8;\n  switch (kind) {{\n{hydrate_cases}      default:\n        throw new RangeError(`Unknown AST node kind ${{kind}}`);\n  }}\n}}\n"
    )
    .unwrap();

    // Emit decodeJs / decodeTs entry point.
    writeln!(
        output,
        "export function {fn_name}(buffer, source, sourceBytes) {{"
    )
    .unwrap();
    output.push_str(DECODE_ENTRY);
    writeln!(
        output,
        "  const lazyAst = new LazyAst(\n    bytes, _dv, _i32,\n    nodeCount, extraCount, stringPoolLength, sourceLength,\n    programIndex, flags,\n    spans, kinds, nodeFlags, payloads, extra, strings,\n    source, sourceBytes, {},\n    hydrateNode,\n    nodeType,\n    KIND_CHILDREN,\n    STATIC_TYPES,\n    KIND_CHILD_MASK,\n    KIND_LIST_MASK,\n    KIND_FIELD_BITS,\n    KIND_CHILD_KINDS,\n    DYNAMIC_TYPES,\n  );",
        if is_ts { "true" } else { "false" }
    )
    .unwrap();
    output.push_str(
        "  const decodeProgram = () => lazyAst.hydrate(programIndex);\n  return createDecodeResult({\n    program: decodeProgram,\n    comments: decodeComments,\n    diagnostics: decodeDiagnostics,\n  });\n}\n",
    );

    // Replace enum names with numeric indices.
    for (index, (name, _)) in decoder_enums.iter().enumerate() {
        for helper in ["enumValue", "optionalEnum"] {
            output = output.replace(
                &format!("{helper}(\"{name}\","),
                &format!("{helper}({index},"),
            );
        }
    }
    output
}

fn build_lazy_spec(
    ast: &AstStruct,
    raw_fields: &[RawField],
    is_ts: bool,
) -> (String, Option<String>, Option<String>, Vec<LazyField>) {
    let name = ast.name.as_str();
    match name {
        "Program" => {
            let dir = find_raw(raw_fields, "directives");
            let body = find_raw(raw_fields, "body");
            let hb = find_raw(raw_fields, "hashbang");
            let (d_s, d_e) = dir.range.as_ref().unwrap();
            let (b_s, b_e) = body.range.as_ref().unwrap();
            let start_custom = if is_ts {
                Some(format!(
                    "(() => {{ const _end = a.i32[((a.spans + s.id * 8) >> 2) + 1]; const _ds = {d_s}, _de = {d_e}, _bs = {b_s}, _be = {b_e}; const _fid = _ds < _de ? a.i32[(a.extra >> 2) + _ds] : (_bs < _be ? a.i32[(a.extra >> 2) + _bs] : -1); if (_fid === -1) return _end; const first = a.hydrate(_fid); const decl = first.declaration ?? first; const firstStart = first.start ?? _end; return Math.min(firstStart, decl?.decorators?.[0]?.start ?? firstStart); }})()"
                ))
            } else {
                None
            };
            let fields = vec![
                LazyField {
                    name: "sourceType".into(),
                    read_expr: "enumValue(\"SourceType\", a.flags & 3)".into(),
                    needs_extra_id: false,
                    needs_span: false,
                },
                lazy_field_from_raw(hb),
                LazyField {
                    name: "body".into(),
                    read_expr: format!("readListPair(a, s, {d_s}, {d_e}, {b_s}, {b_e})"),
                    needs_extra_id: dir.needs_extra_id || body.needs_extra_id,
                    needs_span: false,
                },
            ];
            ("\"Program\"".into(), start_custom, None, fields)
        }
        "FunctionBody" | "TsModuleBlock" => {
            let dir = find_raw(raw_fields, "directives");
            let body = find_raw(raw_fields, "body");
            let (d_s, d_e) = dir.range.as_ref().unwrap();
            let (b_s, b_e) = body.range.as_ref().unwrap();
            let ty = if name == "TsModuleBlock" {
                "\"TSModuleBlock\""
            } else {
                "\"BlockStatement\""
            };
            let fields = vec![LazyField {
                name: "body".into(),
                read_expr: format!("readListPair(a, s, {d_s}, {d_e}, {b_s}, {b_e})"),
                needs_extra_id: dir.needs_extra_id || body.needs_extra_id,
                needs_span: false,
            }];
            (ty.into(), None, None, fields)
        }
        "FormalParameterRest" => {
            let arg = find_raw(raw_fields, "argument");
            let mut fields = vec![lazy_field_from_raw(arg)];
            if is_ts {
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "decorators")));
                fields.push(lazy_extra_field("optional", "false"));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "typeAnnotation")));
                fields.push(lazy_extra_field("value", "null"));
            }
            ("\"RestElement\"".into(), None, None, fields)
        }
        "VariableDeclarator" => {
            let id_f = find_raw(raw_fields, "id");
            let init_f = find_raw(raw_fields, "init");
            let id_lazy = if is_ts {
                let id_idx = read_i32(&id_f.location, id_f.aligned_i32);
                let ann = find_raw(raw_fields, "typeAnnotation");
                LazyField {
                    name: "id".into(),
                    read_expr: format!(
                        "(() => {{ const _id = a.hydrate({id_idx}); _id[LAZY_NODE].owner = s; const _ta = {}; beginInit(); _id.typeAnnotation = _ta; _id.end = _ta?.end ?? _id.end; endInit(); return _id; }})()",
                        ann.read_expr
                    ),
                    needs_extra_id: id_f.needs_extra_id || ann.needs_extra_id,
                    needs_span: false,
                }
            } else {
                lazy_field_from_raw(id_f)
            };
            let mut fields = vec![id_lazy, lazy_field_from_raw(init_f)];
            if is_ts {
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "definite")));
            }
            ("\"VariableDeclarator\"".into(), None, None, fields)
        }
        "CatchClause" => {
            let param_f = find_raw(raw_fields, "param");
            let body_f = find_raw(raw_fields, "body");
            let param_lazy = if is_ts {
                let p_idx = read_i32(&param_f.location, param_f.aligned_i32);
                let ann = find_raw(raw_fields, "typeAnnotation");
                LazyField {
                    name: "param".into(),
                    read_expr: format!(
                        "(() => {{ const _p = readOptNode(a, {p_idx}); if (_p !== null) {{ _p[LAZY_NODE].owner = s; const _ta = {}; beginInit(); _p.typeAnnotation = _ta; _p.end = _ta?.end ?? _p.end; endInit(); }} return _p; }})()",
                        ann.read_expr
                    ),
                    needs_extra_id: param_f.needs_extra_id || ann.needs_extra_id,
                    needs_span: false,
                }
            } else {
                lazy_field_from_raw(param_f)
            };
            (
                "\"CatchClause\"".into(),
                None,
                None,
                vec![param_lazy, lazy_field_from_raw(body_f)],
            )
        }
        "Function" => {
            let ft = find_raw(raw_fields, "functionType");
            let params_f = find_raw(raw_fields, "params");
            let params_id = read_i32(&params_f.location, params_f.aligned_i32);
            let (this_id, this_extra) = if is_ts {
                let tp = find_raw(raw_fields, "thisParam");
                (read_i32(&tp.location, tp.aligned_i32), tp.needs_extra_id)
            } else {
                ("NULL".into(), false)
            };
            let mut fields = vec![
                lazy_field_from_raw(find_raw(raw_fields, "id")),
                lazy_field_from_raw(find_raw(raw_fields, "generator")),
                lazy_field_from_raw(find_raw(raw_fields, "async")),
                LazyField {
                    name: "params".into(),
                    read_expr: format!("readParams(a, s, {params_id}, {this_id})"),
                    needs_extra_id: params_f.needs_extra_id || this_extra,
                    needs_span: false,
                },
                lazy_field_from_raw(find_raw(raw_fields, "body")),
                lazy_extra_field("expression", "false"),
            ];
            if is_ts {
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "typeParameters")));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "returnType")));
                fields.push(lazy_extra_field("declare", "false"));
            }
            (ft.read_expr.clone(), None, None, fields)
        }
        "TsFunction" => {
            let params_f = find_raw(raw_fields, "params");
            let params_id = read_i32(&params_f.location, params_f.aligned_i32);
            let tp = find_raw(raw_fields, "thisParam");
            let this_id = read_i32(&tp.location, tp.aligned_i32);
            let fields = vec![
                lazy_field_from_raw(find_raw(raw_fields, "id")),
                lazy_field_from_raw(find_raw(raw_fields, "generator")),
                lazy_field_from_raw(find_raw(raw_fields, "async")),
                LazyField {
                    name: "params".into(),
                    read_expr: format!("readParams(a, s, {params_id}, {this_id})"),
                    needs_extra_id: params_f.needs_extra_id || tp.needs_extra_id,
                    needs_span: false,
                },
                lazy_extra_field("body", "null"),
                lazy_extra_field("expression", "false"),
                lazy_field_from_raw(find_raw(raw_fields, "typeParameters")),
                lazy_field_from_raw(find_raw(raw_fields, "returnType")),
                lazy_field_from_raw(find_raw(raw_fields, "declare")),
            ];
            (
                "s.typeOverride ?? \"TSDeclareFunction\"".into(),
                None,
                None,
                fields,
            )
        }
        "ArrowFunctionExpression" => {
            let params_f = find_raw(raw_fields, "params");
            let params_id = read_i32(&params_f.location, params_f.aligned_i32);
            let mut fields = vec![
                lazy_extra_field("id", "null"),
                lazy_extra_field("generator", "false"),
                lazy_field_from_raw(find_raw(raw_fields, "async")),
                LazyField {
                    name: "params".into(),
                    read_expr: format!("readParams(a, s, {params_id}, NULL)"),
                    needs_extra_id: params_f.needs_extra_id,
                    needs_span: false,
                },
                lazy_field_from_raw(find_raw(raw_fields, "body")),
                lazy_field_from_raw(find_raw(raw_fields, "expression")),
            ];
            if is_ts {
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "typeParameters")));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "returnType")));
            }
            ("\"ArrowFunctionExpression\"".into(), None, None, fields)
        }
        "Directive" => {
            let expr_f = find_raw(raw_fields, "expression");
            let val_f = find_raw(raw_fields, "value");
            let expr_id = read_i32(&expr_f.location, expr_f.aligned_i32);
            let fields = vec![
                LazyField {
                    name: "expression".into(),
                    read_expr: format!(
                        "(() => {{ const _e = a.hydrate({expr_id}); _e[LAZY_NODE].owner = s; return _e; }})()"
                    ),
                    needs_extra_id: expr_f.needs_extra_id,
                    needs_span: false,
                },
                LazyField {
                    name: "directive".into(),
                    read_expr: format!(
                        "(() => {{ const _eid = {expr_id}; const _esp = (a.spans + _eid * 8) >> 2; const exprStart = a.i32[_esp]; const exprEnd = a.i32[_esp + 1]; return {}; }})()",
                        val_f.read_expr
                    ),
                    needs_extra_id: expr_f.needs_extra_id || val_f.needs_extra_id,
                    needs_span: false,
                },
            ];
            ("\"ExpressionStatement\"".into(), None, None, fields)
        }
        "StringLiteral" => {
            let val_f = find_raw(raw_fields, "value");
            let raw_f = find_raw(raw_fields, "raw");
            (
                "\"Literal\"".into(),
                None,
                None,
                vec![lazy_field_from_raw(val_f), lazy_field_from_raw(raw_f)],
            )
        }
        "NumericLiteral" => {
            let val_f = find_raw(raw_fields, "value");
            let raw_f = find_raw(raw_fields, "raw");
            (
                "\"Literal\"".into(),
                None,
                None,
                vec![lazy_field_from_raw(val_f), lazy_field_from_raw(raw_f)],
            )
        }
        "BigIntLiteral" => {
            let fields = vec![
                LazyField {
                    name: "value".into(),
                    read_expr: "BigInt(a.source.slice(start, end - 1).replaceAll(\"_\", \"\"))"
                        .into(),
                    needs_extra_id: false,
                    needs_span: true,
                },
                LazyField {
                    name: "raw".into(),
                    read_expr: "a.source.slice(start, end)".into(),
                    needs_extra_id: false,
                    needs_span: true,
                },
                LazyField {
                    name: "bigint".into(),
                    read_expr:
                        "BigInt(a.source.slice(start, end - 1).replaceAll(\"_\", \"\")).toString()"
                            .into(),
                    needs_extra_id: false,
                    needs_span: true,
                },
            ];
            ("\"Literal\"".into(), None, None, fields)
        }
        "BooleanLiteral" => {
            let val_f = find_raw(raw_fields, "value");
            let fields = vec![
                lazy_field_from_raw(val_f),
                LazyField {
                    name: "raw".into(),
                    read_expr: format!("({}) ? \"true\" : \"false\"", val_f.read_expr),
                    needs_extra_id: val_f.needs_extra_id,
                    needs_span: false,
                },
            ];
            ("\"Literal\"".into(), None, None, fields)
        }
        "NullLiteral" => (
            "\"Literal\"".into(),
            None,
            None,
            vec![
                lazy_extra_field("value", "null"),
                lazy_extra_field("raw", "\"null\""),
            ],
        ),
        "RegExpLiteral" => {
            let fields = vec![
                LazyField {
                    name: "value".into(),
                    read_expr: "(() => { const sep = a.source.lastIndexOf(\"/\", end - 1); try { return new RegExp(a.source.slice(start + 1, sep), a.source.slice(sep + 1, end)); } catch { return null; } })()".into(),
                    needs_extra_id: false,
                    needs_span: true,
                },
                LazyField {
                    name: "raw".into(),
                    read_expr: "a.source.slice(start, end)".into(),
                    needs_extra_id: false,
                    needs_span: true,
                },
                LazyField {
                    name: "regex".into(),
                    read_expr: "(() => { const sep = a.source.lastIndexOf(\"/\", end - 1); const pat = a.source.slice(start + 1, sep); const fl = a.source.slice(sep + 1, end); return makeTrackedPair(s, 32, \"pattern\", pat, \"flags\", [...fl].sort().join(\"\")); })()".into(),
                    needs_extra_id: false,
                    needs_span: true,
                },
            ];
            ("\"Literal\"".into(), None, None, fields)
        }
        "TemplateElement" => {
            let raw_f = find_raw(raw_fields, "raw");
            let cooked_f = find_raw(raw_fields, "cooked");
            let undef_f = find_raw_rust(raw_fields, "is_cooked_undefined");
            let tail_f = find_raw(raw_fields, "tail");
            let start_custom = if is_ts {
                Some("a.i32[(a.spans + s.id * 8) >> 2] - 1".into())
            } else {
                None
            };
            let end_custom = if is_ts {
                Some(format!(
                    "a.i32[((a.spans + s.id * 8) >> 2) + 1] + (({}) ? 1 : 2)",
                    tail_f.read_expr
                ))
            } else {
                None
            };
            let fields = vec![
                LazyField {
                    name: "value".into(),
                    read_expr: format!(
                        "makeTrackedPair(s, 8, \"raw\", {}, \"cooked\", ({}) ? null : ({}))",
                        raw_f.read_expr, undef_f.read_expr, cooked_f.read_expr
                    ),
                    needs_extra_id: raw_f.needs_extra_id
                        || cooked_f.needs_extra_id
                        || undef_f.needs_extra_id,
                    needs_span: true,
                },
                lazy_field_from_raw(tail_f),
            ];
            (
                "\"TemplateElement\"".into(),
                start_custom,
                end_custom,
                fields,
            )
        }
        "Class" => {
            let ct = find_raw(raw_fields, "classType");
            let mut fields = vec![
                lazy_field_from_raw(find_raw(raw_fields, "decorators")),
                lazy_field_from_raw(find_raw(raw_fields, "id")),
                lazy_field_from_raw(find_raw(raw_fields, "superClass")),
                lazy_field_from_raw(find_raw(raw_fields, "body")),
            ];
            if is_ts {
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "typeParameters")));
                fields.push(lazy_field_from_raw(find_raw(
                    raw_fields,
                    "superTypeArguments",
                )));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "implements")));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "abstract")));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "declare")));
            }
            (ct.read_expr.clone(), None, None, fields)
        }
        "MethodDefinition" | "TsMethodDefinition" => {
            let ty = if is_ts {
                let abs = find_raw(raw_fields, "abstract");
                format!(
                    "({}) ? \"TSAbstractMethodDefinition\" : \"MethodDefinition\"",
                    abs.read_expr
                )
            } else {
                "\"MethodDefinition\"".into()
            };
            let val_f = find_raw(raw_fields, "value");
            let val_lazy = if name == "TsMethodDefinition" {
                let v_idx = read_i32(&val_f.location, val_f.aligned_i32);
                LazyField {
                    name: "value".into(),
                    read_expr: format!("a.hydrate({v_idx}, \"TSEmptyBodyFunctionExpression\")"),
                    needs_extra_id: val_f.needs_extra_id,
                    needs_span: false,
                }
            } else {
                lazy_field_from_raw(val_f)
            };
            let mut fields = vec![
                lazy_field_from_raw(find_raw(raw_fields, "decorators")),
                lazy_field_from_raw(find_raw(raw_fields, "key")),
                val_lazy,
                lazy_field_from_raw(find_raw(raw_fields, "kind")),
                lazy_field_from_raw(find_raw(raw_fields, "computed")),
                lazy_field_from_raw(find_raw(raw_fields, "static")),
            ];
            if is_ts {
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "override")));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "optional")));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "accessibility")));
            }
            (ty, None, None, fields)
        }
        "PropertyDefinition" => {
            let acc = find_raw(raw_fields, "accessor");
            let ty = if is_ts {
                let abs = find_raw(raw_fields, "abstract");
                format!(
                    "({}) ? (({}) ? \"TSAbstractAccessorProperty\" : \"TSAbstractPropertyDefinition\") : (({}) ? \"AccessorProperty\" : \"PropertyDefinition\")",
                    abs.read_expr, acc.read_expr, acc.read_expr
                )
            } else {
                format!(
                    "({}) ? \"AccessorProperty\" : \"PropertyDefinition\"",
                    acc.read_expr
                )
            };
            let mut fields = vec![
                lazy_field_from_raw(find_raw(raw_fields, "decorators")),
                lazy_field_from_raw(find_raw(raw_fields, "key")),
                lazy_field_from_raw(find_raw(raw_fields, "value")),
                lazy_field_from_raw(find_raw(raw_fields, "computed")),
                lazy_field_from_raw(find_raw(raw_fields, "static")),
            ];
            if is_ts {
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "typeAnnotation")));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "declare")));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "override")));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "optional")));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "definite")));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "readonly")));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "accessibility")));
            }
            (ty, None, None, fields)
        }
        "UnaryExpression" => (
            "\"UnaryExpression\"".into(),
            None,
            None,
            vec![
                lazy_field_from_raw(find_raw(raw_fields, "operator")),
                lazy_extra_field("prefix", "true"),
                lazy_field_from_raw(find_raw(raw_fields, "argument")),
            ],
        ),
        "BindingProperty" => {
            let mut fields = vec![
                lazy_extra_field("kind", "\"init\""),
                lazy_field_from_raw(find_raw(raw_fields, "key")),
                lazy_field_from_raw(find_raw(raw_fields, "value")),
                lazy_extra_field("method", "false"),
                lazy_field_from_raw(find_raw(raw_fields, "shorthand")),
                lazy_field_from_raw(find_raw(raw_fields, "computed")),
            ];
            if is_ts {
                fields.push(lazy_extra_field("optional", "false"));
            }
            ("\"Property\"".into(), None, None, fields)
        }
        "ArrayPattern" => {
            let elems = find_raw(raw_fields, "elements");
            let rest = find_raw(raw_fields, "rest");
            let (e_s, e_e) = elems.range.as_ref().unwrap();
            let rest_id = read_i32(&rest.location, rest.aligned_i32);
            let mut fields = vec![LazyField {
                name: "elements".into(),
                read_expr: format!("readListWithRest(a, s, {e_s}, {e_e}, true, {rest_id})"),
                needs_extra_id: elems.needs_extra_id || rest.needs_extra_id,
                needs_span: false,
            }];
            if is_ts {
                fields.push(lazy_extra_field("decorators", "[]"));
                fields.push(lazy_extra_field("optional", "false"));
                fields.push(lazy_extra_field("typeAnnotation", "null"));
            }
            ("\"ArrayPattern\"".into(), None, None, fields)
        }
        "ObjectPattern" => {
            let props = find_raw(raw_fields, "properties");
            let rest = find_raw(raw_fields, "rest");
            let (p_s, p_e) = props.range.as_ref().unwrap();
            let rest_id = read_i32(&rest.location, rest.aligned_i32);
            let mut fields = vec![LazyField {
                name: "properties".into(),
                read_expr: format!("readListWithRest(a, s, {p_s}, {p_e}, false, {rest_id})"),
                needs_extra_id: props.needs_extra_id || rest.needs_extra_id,
                needs_span: false,
            }];
            if is_ts {
                fields.push(lazy_extra_field("decorators", "[]"));
                fields.push(lazy_extra_field("optional", "false"));
                fields.push(lazy_extra_field("typeAnnotation", "null"));
            }
            ("\"ObjectPattern\"".into(), None, None, fields)
        }
        "JsxText" => {
            let val_f = find_raw(raw_fields, "value");
            (
                "\"JSXText\"".into(),
                None,
                None,
                vec![
                    lazy_field_from_raw(val_f),
                    LazyField {
                        name: "raw".into(),
                        read_expr: "a.source.slice(start, end)".into(),
                        needs_extra_id: false,
                        needs_span: true,
                    },
                ],
            )
        }
        "TsFunctionType"
        | "TsConstructorType"
        | "TsMethodSignature"
        | "TsCallSignatureDeclaration"
        | "TsConstructSignatureDeclaration" => {
            let params_f = find_raw(raw_fields, "params");
            let params_id = read_i32(&params_f.location, params_f.aligned_i32);
            let (this_id, this_extra) = if matches!(
                name,
                "TsFunctionType" | "TsMethodSignature" | "TsCallSignatureDeclaration"
            ) {
                let tp = find_raw(raw_fields, "thisParam");
                (read_i32(&tp.location, tp.aligned_i32), tp.needs_extra_id)
            } else {
                ("NULL".into(), false)
            };
            let mut fields = Vec::new();
            if name == "TsConstructorType" {
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "abstract")));
            }
            if name == "TsMethodSignature" {
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "key")));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "computed")));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "optional")));
                fields.push(lazy_field_from_raw(find_raw(raw_fields, "kind")));
            }
            fields.push(lazy_field_from_raw(find_raw(raw_fields, "typeParameters")));
            fields.push(LazyField {
                name: "params".into(),
                read_expr: format!("readParams(a, s, {params_id}, {this_id})"),
                needs_extra_id: params_f.needs_extra_id || this_extra,
                needs_span: false,
            });
            fields.push(lazy_field_from_raw(find_raw(raw_fields, "returnType")));
            if name == "TsMethodSignature" {
                fields.push(lazy_extra_field("accessibility", "null"));
                fields.push(lazy_extra_field("readonly", "false"));
                fields.push(lazy_extra_field("static", "false"));
            }
            (format!("\"{}\"", estree_type(name)), None, None, fields)
        }
        "TsMappedType" => {
            let opt = find_raw(raw_fields, "optional");
            let fields = vec![
                lazy_field_from_raw(find_raw(raw_fields, "key")),
                lazy_field_from_raw(find_raw(raw_fields, "constraint")),
                lazy_field_from_raw(find_raw(raw_fields, "nameType")),
                lazy_field_from_raw(find_raw(raw_fields, "typeAnnotation")),
                LazyField {
                    name: "optional".into(),
                    read_expr: format!(
                        "(() => {{ const _o = {}; return _o === null ? false : _o; }})()",
                        opt.read_expr
                    ),
                    needs_extra_id: opt.needs_extra_id,
                    needs_span: false,
                },
                lazy_field_from_raw(find_raw(raw_fields, "readonly")),
            ];
            ("\"TSMappedType\"".into(), None, None, fields)
        }
        "TsGlobalDeclaration" => {
            let fields = vec![
                lazy_field_from_raw(find_raw(raw_fields, "id")),
                lazy_field_from_raw(find_raw(raw_fields, "body")),
                lazy_extra_field("kind", "\"global\""),
                lazy_field_from_raw(find_raw(raw_fields, "declare")),
                lazy_extra_field("global", "true"),
            ];
            ("\"TSModuleDeclaration\"".into(), None, None, fields)
        }
        "TsThisParameter" => {
            let fields = vec![
                lazy_extra_field("decorators", "[]"),
                lazy_extra_field("name", "\"this\""),
                lazy_extra_field("optional", "false"),
                lazy_field_from_raw(find_raw(raw_fields, "typeAnnotation")),
            ];
            ("\"Identifier\"".into(), None, None, fields)
        }
        _ => {
            let mut fields: Vec<LazyField> = raw_fields
                .iter()
                .filter(|f| is_ts || !is_ts_field(name, &f.estree_name))
                .map(|f| {
                    if (name == "JsxAttribute" && f.estree_name == "value")
                        || (name == "ObjectProperty" && f.estree_name == "key")
                    {
                        LazyField {
                            name: f.estree_name.clone(),
                            read_expr: format!(
                                "(() => {{ const _c = {}; if (_c !== null) _c[LAZY_NODE].owner = s; return _c; }})()",
                                f.read_expr
                            ),
                            needs_extra_id: f.needs_extra_id,
                            needs_span: false,
                        }
                    } else {
                        lazy_field_from_raw(f)
                    }
                })
                .collect();
            if is_ts {
                for &(extra_name, extra_val) in ts_extra_fields(name) {
                    fields.push(lazy_extra_field(extra_name, extra_val));
                }
            }
            (format!("\"{}\"", estree_type(name)), None, None, fields)
        }
    }
}

fn write_dynamic_type_case(
    output: &mut String,
    kind: usize,
    ast: &AstStruct,
    raw_fields: &[RawField],
    is_ts: bool,
) {
    match ast.name.as_str() {
        "Function" => {
            let ft = find_raw(raw_fields, "functionType");
            let ex = if ft.needs_extra_id {
                extra_offset_expr(ast)
            } else {
                String::new()
            };
            writeln!(
                output,
                "    case {kind}: {{ {ex} return {}; }}",
                ft.read_expr
            )
            .unwrap();
        }
        "TsFunction" => {
            writeln!(
                output,
                "    case {kind}: return typeOverride ?? \"TSDeclareFunction\";"
            )
            .unwrap();
        }
        "Class" => {
            let ct = find_raw(raw_fields, "classType");
            let ex = if ct.needs_extra_id {
                extra_offset_expr(ast)
            } else {
                String::new()
            };
            writeln!(
                output,
                "    case {kind}: {{ {ex} return {}; }}",
                ct.read_expr
            )
            .unwrap();
        }
        "MethodDefinition" | "TsMethodDefinition" => {
            if is_ts {
                let abs = find_raw(raw_fields, "abstract");
                let ex = if abs.needs_extra_id {
                    extra_offset_expr(ast)
                } else {
                    String::new()
                };
                writeln!(
                    output,
                    "    case {kind}: {{ {ex} return ({}) ? \"TSAbstractMethodDefinition\" : \"MethodDefinition\"; }}",
                    abs.read_expr
                )
                .unwrap();
            } else {
                writeln!(output, "    case {kind}: return \"MethodDefinition\";").unwrap();
            }
        }
        "PropertyDefinition" => {
            let acc = find_raw(raw_fields, "accessor");
            let ex = if acc.needs_extra_id
                || (is_ts && find_raw(raw_fields, "abstract").needs_extra_id)
            {
                extra_offset_expr(ast)
            } else {
                String::new()
            };
            if is_ts {
                let abs = find_raw(raw_fields, "abstract");
                writeln!(
                    output,
                    "    case {kind}: {{ {ex} const _acc = {}; return ({}) ? (_acc ? \"TSAbstractAccessorProperty\" : \"TSAbstractPropertyDefinition\") : (_acc ? \"AccessorProperty\" : \"PropertyDefinition\"); }}",
                    acc.read_expr, abs.read_expr
                )
                .unwrap();
            } else {
                writeln!(
                    output,
                    "    case {kind}: {{ {ex} return ({}) ? \"AccessorProperty\" : \"PropertyDefinition\"; }}",
                    acc.read_expr
                )
                .unwrap();
            }
        }
        "FormalParameter" => {
            let pat = find_raw(raw_fields, "pattern");
            let init = find_raw(raw_fields, "initializer");
            let ex = if pat.needs_extra_id || init.needs_extra_id {
                extra_offset_expr(ast)
            } else {
                String::new()
            };
            let pat_id = read_i32(&pat.location, pat.aligned_i32);
            let init_id = read_i32(&init.location, init.aligned_i32);
            writeln!(
                output,
                "    case {kind}: {{ {ex} return {init_id} !== NULL ? \"AssignmentPattern\" : nodeType(a, {pat_id}); }}"
            )
            .unwrap();
        }
        "TsIndexSignatureParameter" => {
            let n = find_raw(raw_fields, "name");
            let ex = if n.needs_extra_id {
                extra_offset_expr(ast)
            } else {
                String::new()
            };
            let n_id = read_i32(&n.location, n.aligned_i32);
            writeln!(
                output,
                "    case {kind}: {{ {ex} return nodeType(a, {n_id}); }}"
            )
            .unwrap();
        }
        _ => {}
    }
}

fn write_kind_child_fn(
    output: &mut String,
    _kind: usize,
    ast: &AstStruct,
    raw_fields: &[RawField],
    _schema: &Schema,
    is_ts: bool,
) -> String {
    let name = ast.name.as_str();
    match name {
        "FormalParameter" => {
            let pat = find_raw(raw_fields, "pattern");
            let init = find_raw(raw_fields, "initializer");
            let pat_id = read_i32(&pat.location, pat.aligned_i32);
            let init_id = read_i32(&init.location, init.aligned_i32);
            let ex = if pat.needs_extra_id || init.needs_extra_id || is_ts {
                extra_offset_expr(ast)
            } else {
                String::new()
            };
            if is_ts {
                let ann = find_raw(raw_fields, "typeAnnotation");
                let ann_id = read_i32(&ann.location, ann.aligned_i32);
                let decs = find_raw(raw_fields, "decorators");
                let (ds, de) = decs.range.as_ref().unwrap();
                writeln!(
                    output,
                    "function vc_FormalParameter(a, index, ctx) {{\n\
  const payload = a.payloads + index * 8;\n\
  {ex}\n\
  const _p = {pat_id};\n\
  const _init = {init_id};\n\
  const _ann = {ann_id};\n\
  if (ctx.visitNumRange({ds}, {de}, index, \"decorators\")) return true;\n\
  if (_init !== NULL) {{\n\
    if (ctx.visitNumProjected(_p, _ann, index, \"left\")) return true;\n\
    if (ctx.visitNumScalar(_init, index, \"right\")) return true;\n\
    return true;\n\
  }}\n\
  const _fn = KIND_CHILDREN[a.bytes[a.kinds + _p]];\n\
  if (_fn !== null) {{\n\
    if (_fn === false || !_fn(a, _p, ctx, index)) return false;\n\
    if (ctx.stopped) return true;\n\
  }}\n\
  if (_ann !== NULL && ctx.visitNumScalar(_ann, index, \"typeAnnotation\")) return true;\n\
  return true;\n\
}}"
                )
                .unwrap();
            } else {
                writeln!(
                    output,
                    "function vc_FormalParameter(a, index, ctx) {{\n\
  const payload = a.payloads + index * 8;\n\
  {ex}\n\
  const _p = {pat_id};\n\
  const _init = {init_id};\n\
  if (_init !== NULL) {{\n\
    if (ctx.visitNumScalar(_p, index, \"left\")) return true;\n\
    if (ctx.visitNumScalar(_init, index, \"right\")) return true;\n\
    return true;\n\
  }}\n\
  const _fn = KIND_CHILDREN[a.bytes[a.kinds + _p]];\n\
  return _fn === null ? true : _fn === false ? false : _fn(a, _p, ctx, index);\n\
}}"
                )
                .unwrap();
            }
            return "vc_FormalParameter".into();
        }
        // Wrapper nodes with projected annotations fall back to JS child traversal on that node.
        "FormalParameters" | "TsIndexSignatureParameter" => {
            return "false".into();
        }
        "StringLiteral" | "NumericLiteral" | "BigIntLiteral" | "BooleanLiteral" | "NullLiteral"
        | "RegExpLiteral" | "TemplateElement" | "JsxText" => {
            return "null".into();
        }
        _ => {}
    }

    let mut body = String::new();
    let emit_scalar = |out: &mut String,
                       f: &RawField,
                       key: &str,
                       opt: bool,
                       type_ov: Option<&str>| {
        let id_expr = read_i32(&f.location, f.aligned_i32);
        let ov_arg = match type_ov {
            Some(ov) => format!(", \"{ov}\""),
            None => String::new(),
        };
        if opt {
            writeln!(out, "      {{ const _c = {id_expr}; if (_c !== NULL && ctx.visitNumScalar(_c, index, \"{key}\"{ov_arg})) return true; }}").unwrap();
        } else {
            writeln!(
                out,
                "      if (ctx.visitNumScalar({id_expr}, index, \"{key}\"{ov_arg})) return true;"
            )
            .unwrap();
        }
    };
    let emit_list = |out: &mut String, f: &RawField, key: &str| {
        let (s, e) = f.range.as_ref().unwrap();
        writeln!(
            out,
            "      if (ctx.visitNumRange({s}, {e}, index, \"{key}\")) return true;"
        )
        .unwrap();
    };

    match name {
        "Program" => {
            emit_scalar(
                &mut body,
                find_raw(raw_fields, "hashbang"),
                "hashbang",
                true,
                None,
            );
            let dir = find_raw(raw_fields, "directives");
            let bd = find_raw(raw_fields, "body");
            let (ds, de) = dir.range.as_ref().unwrap();
            let (bs, be) = bd.range.as_ref().unwrap();
            writeln!(body, "      if (ctx.visitNumRangePair({ds}, {de}, {bs}, {be}, index, \"body\")) return true;").unwrap();
        }
        "FunctionBody" | "TsModuleBlock" => {
            let dir = find_raw(raw_fields, "directives");
            let bd = find_raw(raw_fields, "body");
            let (ds, de) = dir.range.as_ref().unwrap();
            let (bs, be) = bd.range.as_ref().unwrap();
            writeln!(body, "      if (ctx.visitNumRangePair({ds}, {de}, {bs}, {be}, index, \"body\")) return true;").unwrap();
        }
        "VariableDeclarator" => {
            if is_ts {
                let id_f = find_raw(raw_fields, "id");
                let ann = find_raw(raw_fields, "typeAnnotation");
                let id_expr = read_i32(&id_f.location, id_f.aligned_i32);
                let ann_id = read_i32(&ann.location, ann.aligned_i32);
                writeln!(body, "      if (ctx.visitNumProjected({id_expr}, {ann_id}, index, \"id\")) return true;").unwrap();
            } else {
                emit_scalar(&mut body, find_raw(raw_fields, "id"), "id", false, None);
            }
            emit_scalar(&mut body, find_raw(raw_fields, "init"), "init", true, None);
        }
        "CatchClause" => {
            if is_ts {
                let param_f = find_raw(raw_fields, "param");
                let ann = find_raw(raw_fields, "typeAnnotation");
                let param_expr = read_i32(&param_f.location, param_f.aligned_i32);
                let ann_id = read_i32(&ann.location, ann.aligned_i32);
                writeln!(body, "      {{ const _c = {param_expr}; if (_c !== NULL && ctx.visitNumProjected(_c, {ann_id}, index, \"param\")) return true; }}").unwrap();
            } else {
                emit_scalar(
                    &mut body,
                    find_raw(raw_fields, "param"),
                    "param",
                    true,
                    None,
                );
            }
            emit_scalar(&mut body, find_raw(raw_fields, "body"), "body", false, None);
        }
        "Function" | "TsFunction" | "ArrowFunctionExpression" => {
            if name != "ArrowFunctionExpression" {
                emit_scalar(&mut body, find_raw(raw_fields, "id"), "id", true, None);
            }
            if is_ts {
                emit_scalar(
                    &mut body,
                    find_raw(raw_fields, "typeParameters"),
                    "typeParameters",
                    true,
                    None,
                );
            }
            let params_f = find_raw(raw_fields, "params");
            let params_id = read_i32(&params_f.location, params_f.aligned_i32);
            let this_id = if is_ts && name != "ArrowFunctionExpression" {
                let tp = find_raw(raw_fields, "thisParam");
                read_i32(&tp.location, tp.aligned_i32)
            } else {
                "NULL".into()
            };
            writeln!(
                body,
                "      if (visitNumParams(a, {params_id}, {this_id}, index, ctx)) return true;"
            )
            .unwrap();
            if is_ts {
                emit_scalar(
                    &mut body,
                    find_raw(raw_fields, "returnType"),
                    "returnType",
                    true,
                    None,
                );
            }
            if name != "TsFunction" {
                emit_scalar(&mut body, find_raw(raw_fields, "body"), "body", false, None);
            }
        }
        "Class" => {
            emit_list(&mut body, find_raw(raw_fields, "decorators"), "decorators");
            emit_scalar(&mut body, find_raw(raw_fields, "id"), "id", true, None);
            if is_ts {
                emit_scalar(
                    &mut body,
                    find_raw(raw_fields, "typeParameters"),
                    "typeParameters",
                    true,
                    None,
                );
            }
            emit_scalar(
                &mut body,
                find_raw(raw_fields, "superClass"),
                "superClass",
                true,
                None,
            );
            if is_ts {
                emit_scalar(
                    &mut body,
                    find_raw(raw_fields, "superTypeArguments"),
                    "superTypeArguments",
                    true,
                    None,
                );
                emit_list(&mut body, find_raw(raw_fields, "implements"), "implements");
            }
            emit_scalar(&mut body, find_raw(raw_fields, "body"), "body", false, None);
        }
        "MethodDefinition" | "TsMethodDefinition" => {
            emit_list(&mut body, find_raw(raw_fields, "decorators"), "decorators");
            emit_scalar(&mut body, find_raw(raw_fields, "key"), "key", false, None);
            emit_scalar(
                &mut body,
                find_raw(raw_fields, "value"),
                "value",
                false,
                if name == "TsMethodDefinition" {
                    Some("TSEmptyBodyFunctionExpression")
                } else {
                    None
                },
            );
        }
        "PropertyDefinition" => {
            emit_list(&mut body, find_raw(raw_fields, "decorators"), "decorators");
            emit_scalar(&mut body, find_raw(raw_fields, "key"), "key", false, None);
            if is_ts {
                emit_scalar(
                    &mut body,
                    find_raw(raw_fields, "typeAnnotation"),
                    "typeAnnotation",
                    true,
                    None,
                );
            }
            emit_scalar(
                &mut body,
                find_raw(raw_fields, "value"),
                "value",
                true,
                None,
            );
        }
        "Directive" => {
            emit_scalar(
                &mut body,
                find_raw(raw_fields, "expression"),
                "expression",
                false,
                None,
            );
        }
        "UnaryExpression" => {
            emit_scalar(
                &mut body,
                find_raw(raw_fields, "argument"),
                "argument",
                false,
                None,
            );
        }
        "BindingProperty" => {
            emit_scalar(&mut body, find_raw(raw_fields, "key"), "key", false, None);
            emit_scalar(
                &mut body,
                find_raw(raw_fields, "value"),
                "value",
                false,
                None,
            );
        }
        "FormalParameterRest" => {
            if is_ts {
                emit_list(&mut body, find_raw(raw_fields, "decorators"), "decorators");
            }
            emit_scalar(
                &mut body,
                find_raw(raw_fields, "argument"),
                "argument",
                false,
                None,
            );
            if is_ts {
                emit_scalar(
                    &mut body,
                    find_raw(raw_fields, "typeAnnotation"),
                    "typeAnnotation",
                    true,
                    None,
                );
            }
        }
        "ArrayPattern" => {
            let elems = find_raw(raw_fields, "elements");
            let rest = find_raw(raw_fields, "rest");
            let (s, e) = elems.range.as_ref().unwrap();
            let rest_id = read_i32(&rest.location, rest.aligned_i32);
            writeln!(body, "      if (ctx.visitNumRangeWithRest({s}, {e}, {rest_id}, parentId, \"elements\")) return true;").unwrap();
        }
        "ObjectPattern" => {
            let props = find_raw(raw_fields, "properties");
            let rest = find_raw(raw_fields, "rest");
            let (s, e) = props.range.as_ref().unwrap();
            let rest_id = read_i32(&rest.location, rest.aligned_i32);
            writeln!(body, "      if (ctx.visitNumRangeWithRest({s}, {e}, {rest_id}, parentId, \"properties\")) return true;").unwrap();
        }
        "TsFunctionType"
        | "TsConstructorType"
        | "TsMethodSignature"
        | "TsCallSignatureDeclaration"
        | "TsConstructSignatureDeclaration" => {
            if name == "TsMethodSignature" {
                emit_scalar(&mut body, find_raw(raw_fields, "key"), "key", false, None);
            }
            emit_scalar(
                &mut body,
                find_raw(raw_fields, "typeParameters"),
                "typeParameters",
                true,
                None,
            );
            let params_f = find_raw(raw_fields, "params");
            let params_id = read_i32(&params_f.location, params_f.aligned_i32);
            let this_id = if matches!(
                name,
                "TsFunctionType" | "TsMethodSignature" | "TsCallSignatureDeclaration"
            ) {
                let tp = find_raw(raw_fields, "thisParam");
                read_i32(&tp.location, tp.aligned_i32)
            } else {
                "NULL".into()
            };
            writeln!(
                body,
                "      if (visitNumParams(a, {params_id}, {this_id}, index, ctx)) return true;"
            )
            .unwrap();
            emit_scalar(
                &mut body,
                find_raw(raw_fields, "returnType"),
                "returnType",
                true,
                None,
            );
        }
        "TsMappedType" => {
            emit_scalar(&mut body, find_raw(raw_fields, "key"), "key", false, None);
            emit_scalar(
                &mut body,
                find_raw(raw_fields, "constraint"),
                "constraint",
                false,
                None,
            );
            emit_scalar(
                &mut body,
                find_raw(raw_fields, "nameType"),
                "nameType",
                true,
                None,
            );
            emit_scalar(
                &mut body,
                find_raw(raw_fields, "typeAnnotation"),
                "typeAnnotation",
                true,
                None,
            );
        }
        "TsModuleDeclaration" => {
            emit_scalar(&mut body, find_raw(raw_fields, "id"), "id", false, None);
            emit_scalar(&mut body, find_raw(raw_fields, "body"), "body", true, None);
            emit_scalar(
                &mut body,
                find_raw(raw_fields, "attributes"),
                "attributes",
                true,
                None,
            );
        }
        "TsGlobalDeclaration" => {
            emit_scalar(&mut body, find_raw(raw_fields, "id"), "id", false, None);
            emit_scalar(&mut body, find_raw(raw_fields, "body"), "body", false, None);
        }
        "TsThisParameter" => {
            emit_scalar(
                &mut body,
                find_raw(raw_fields, "typeAnnotation"),
                "typeAnnotation",
                true,
                None,
            );
        }
        _ => {
            for f in raw_fields {
                if !is_ts && is_ts_field(name, &f.estree_name) {
                    continue;
                }
                match f.ty_kind {
                    RawFieldKind::Node => emit_scalar(&mut body, f, &f.estree_name, false, None),
                    RawFieldKind::OptionalNode => {
                        emit_scalar(&mut body, f, &f.estree_name, true, None)
                    }
                    RawFieldKind::List => emit_list(&mut body, f, &f.estree_name),
                    RawFieldKind::Other => {}
                }
            }
        }
    }

    if body.is_empty() {
        "null".into()
    } else {
        let fn_name = format!("vc_{name}");
        if body.contains("parentId") {
            writeln!(
                output,
                "function {fn_name}(a, index, ctx, parentId = index) {{"
            )
            .unwrap();
        } else {
            writeln!(output, "function {fn_name}(a, index, ctx) {{").unwrap();
        }
        writeln!(output, "  const payload = a.payloads + index * 8;").unwrap();
        if body.contains("extraId") {
            writeln!(output, "  {}", extra_offset_expr(ast)).unwrap();
        }
        output.push_str(&body);
        writeln!(output, "  return true;\n}}").unwrap();
        fn_name
    }
}

const PREAMBLE: &str = r#"// generated by tasks/ast_tools, do not edit

import { createDecodeResult, emptyRecords } from "./decode-result.js";
import {
  LAZY_NODE,
  EMPTY_IDS,
  LazyComment,
  LazyNodeBase,
  LazyWrapperState,
  LazyAst,
  beginInit,
  endInit,
  markDirty,
  makeTrackedPair,
} from "./lazy.js";

const NULL = -1;
const HEADER_SIZE = 40;
const NATIVE_LITTLE_ENDIAN =
  new Uint8Array(new Int32Array([1]).buffer)[0] === 1;
const utf8Slice = typeof Buffer !== "undefined" &&
  typeof Buffer.prototype.utf8Slice === "function"
  ? Buffer.prototype.utf8Slice
  : (() => {
      const decoder = new TextDecoder("utf-8", { ignoreBOM: true });
      return function(start, end) {
        return decoder.decode(this.subarray(start, end));
      };
    })();
const fromCharCode = String.fromCharCode;
const shortStringChars = Array(65);
for (let length = 0; length <= 64; length++) {
  shortStringChars[length] = Array(length).fill(0);
}

__ENUMS__
"#;

const LAZY_HELPERS: &str = r#"
function decodePool(bytes) {
  const length = bytes.length;
  if (length <= 64) {
    const chars = shortStringChars[length];
    let i = 0;
    for (; i < length; i++) {
      const byte = bytes[i];
      if (byte >= 0x80) break;
      chars[i] = byte;
    }
    if (i === length) return fromCharCode.apply(null, chars);
  }
  let hasSurrogate = false;
  for (const byte of bytes) {
    if (byte === 0xed) {
      hasSurrogate = true;
      break;
    }
  }
  if (!hasSurrogate) return utf8Slice.call(bytes, 0, length);

  let result = "";
  for (let i = 0; i < bytes.length;) {
    const first = bytes[i];
    if (first < 0x80) {
      result += String.fromCharCode(first);
      i++;
    } else if (first < 0xe0) {
      result += String.fromCharCode(((first & 0x1f) << 6) | (bytes[i + 1] & 0x3f));
      i += 2;
    } else if (first < 0xf0) {
      result += String.fromCharCode(
        ((first & 0x0f) << 12) |
        ((bytes[i + 1] & 0x3f) << 6) |
        (bytes[i + 2] & 0x3f),
      );
      i += 3;
    } else {
      result += String.fromCodePoint(
        ((first & 0x07) << 18) |
        ((bytes[i + 1] & 0x3f) << 12) |
        ((bytes[i + 2] & 0x3f) << 6) |
        (bytes[i + 3] & 0x3f),
      );
      i += 4;
    }
  }
  return result;
}

function copyLittleEndianI32(view) {
  const i32 = new Int32Array(view.byteLength >> 2);
  for (let offset = 0; offset + 4 <= view.byteLength; offset += 4) {
    i32[offset >> 2] = view.getInt32(offset, true);
  }
  return i32;
}

function enumValue(index, value) {
  const values = ENUMS[index];
  return values !== undefined && value < values.length ? values[value] : value;
}

function optionalEnum(index, value) {
  return value === 0xff ? null : enumValue(index, value);
}

function readStr(a, start, end) {
  return decodePool(a.bytes.subarray(
    a.strings + start - a.sourceLength,
    a.strings + end - a.sourceLength,
  ));
}

function readOptNode(a, index) {
  return index === NULL ? null : a.hydrate(index);
}

function readList(a, ownerState, start, end, holes) {
  const len = end - start;
  const result = new Array(len);
  const origIds = new Array(len);
  const extraI32 = a.extra >> 2;
  for (let i = 0; i < len; i++) {
    const index = a.i32[extraI32 + start + i];
    if (holes && index === NULL) {
      result[i] = null;
      origIds[i] = NULL;
    } else {
      const child = a.hydrate(index);
      result[i] = child;
      origIds[i] = child._id;
    }
  }
  return a.trackList(ownerState, result, origIds);
}

function readListPair(a, ownerState, s1, e1, s2, e2) {
  const len = (e1 - s1) + (e2 - s2);
  const result = new Array(len);
  const origIds = new Array(len);
  const extraI32 = a.extra >> 2;
  let out = 0;
  for (let i = s1; i < e1; i++) {
    const child = a.hydrate(a.i32[extraI32 + i]);
    child._owner = ownerState;
    result[out] = child;
    origIds[out++] = child._id;
  }
  for (let i = s2; i < e2; i++) {
    const child = a.hydrate(a.i32[extraI32 + i]);
    result[out] = child;
    origIds[out++] = child._id;
  }
  return a.trackList(ownerState, result, origIds);
}

function readListWithRest(a, ownerState, start, end, holes, restId) {
  const baseLen = end - start;
  const len = baseLen + (restId !== NULL ? 1 : 0);
  const result = new Array(len);
  const origIds = new Array(len);
  const extraI32 = a.extra >> 2;
  for (let i = 0; i < baseLen; i++) {
    const index = a.i32[extraI32 + start + i];
    if (holes && index === NULL) {
      result[i] = null;
      origIds[i] = NULL;
    } else {
      const child = a.hydrate(index);
      result[i] = child;
      origIds[i] = child._id;
    }
  }
  if (restId !== NULL) {
    const rest = a.hydrate(restId);
    result[baseLen] = rest;
    origIds[baseLen] = rest._id;
  }
  return a.trackList(ownerState, result, origIds);
}

function readParams(a, ownerState, paramsId, thisParamId) {
  const payload = a.payloads + paramsId * 8;
  __FP_EXTRA__
  const start = __FP_ITEMS_START__;
  const end = __FP_ITEMS_END__;
  const restId = __FP_REST__;
  const result = [];
  const origIds = [];
  if (thisParamId !== NULL) {
    const tp = a.hydrate(thisParamId);
    result.push(tp);
    origIds.push(tp._id);
  }
  const extraI32 = a.extra >> 2;
  for (let i = start; i < end; i++) {
    const child = a.hydrate(a.i32[extraI32 + i]);
    result.push(child);
    origIds.push(child._id);
  }
  if (restId !== NULL) {
    const rest = a.hydrate(restId);
    result.push(rest);
    origIds.push(rest._id);
  }
  return a.trackList(ownerState, result, origIds);
}

function visitNumParams(a, paramsId, thisParamId, parentId, ctx) {
  const payload = a.payloads + paramsId * 8;
  __FP_EXTRA__
  const start = __FP_ITEMS_START__;
  const end = __FP_ITEMS_END__;
  const restId = __FP_REST__;
  return ctx.visitNumParamsList(thisParamId, start, end, restId, parentId, "params");
}

function makeNode(Ctor, a, id, kind, typeOverride) {
  const obj = new Ctor(a, id, kind, typeOverride);
  a.setCached(id, obj);
  a.hydratedCount++;
  return obj;
}
"#;

const DECODE_ENTRY: &str = r#"
  const arrayBuffer = buffer instanceof ArrayBuffer ? buffer : buffer.buffer;
  const byteOffset = buffer.byteOffset ?? 0;
  const byteLength = buffer.byteLength;
  if (byteLength > 0x7fffffff) {
    throw new RangeError("AST buffer exceeds signed 32-bit range");
  }
  const bytes = new Uint8Array(arrayBuffer, byteOffset, byteLength);
  const _dv = new DataView(arrayBuffer, byteOffset, byteLength);
  const _i32 = NATIVE_LITTLE_ENDIAN && (byteOffset & 3) === 0
    ? new Int32Array(arrayBuffer, byteOffset, byteLength >> 2)
    : copyLittleEndianI32(_dv);
  const nodeCount = _i32[0];
  const extraCount = _i32[1];
  const stringPoolLength = _dv.getUint32(8, true);
  const sourceLength = _dv.getUint32(12, true);
  if (sourceLength + stringPoolLength > 0x7fffffff) {
    throw new RangeError("AST string offsets exceed signed 32-bit range");
  }
  const commentCount = _i32[4];
  const diagnosticCount = _i32[6];
  const programIndex = _i32[7];
  const flags = _i32[8];

  const spans = HEADER_SIZE;
  const kinds = spans + nodeCount * 8;
  const nodeFlags = kinds + nodeCount;
  const payloads = (nodeFlags + nodeCount + 7) & ~7;
  const extra = payloads + nodeCount * 8;
  const strings = extra + extraCount * 4;
  const comments = strings + ((stringPoolLength + 3) & ~3);
  const diagnostics = comments + commentCount * 16;

  const decodeComments = commentCount === 0 ? emptyRecords : () => {
    const result = new Array(commentCount);
    const commentsI32 = comments >> 2;
    for (let index = 0; index < commentCount; index++) {
      const base = commentsI32 + (index << 2);
      result[index] = new LazyComment(source, _i32[base], _i32[base + 1]);
    }
    return result;
  };

  const decodeDiagnostics = diagnosticCount === 0 ? emptyRecords : () => {
    let offset = diagnostics;
    const readU8 = () => bytes[offset++];
    const readU32 = () => {
      const value = _dv.getUint32(offset, true);
      offset += 4;
      return value;
    };
    const readDiagnosticString = () => {
      const length = readU32();
      const value = utf8Slice.call(bytes, offset, offset + length);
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
"#;
