//! Generates the static layout descriptor tables consumed by
//! `crates/swc_ecma_ast/src/native/clone.rs`.
//!
//! Each concrete AST struct emits one `NodeCloneLayout` entry (indexed by
//! `NodeKind`) describing how to clone its eight-byte `NodePayload` and, for
//! `Partial` layouts, pointing into a deduplicated `EXTRA_CLONE_OPS` slice
//! describing each field stored in `extra_data`.

use std::collections::HashSet;

use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use crate::{
    AST_CRATE_PATH,
    generator::{ast_node::concrete_node_kinds, ast_visitor::is_ts_type_root},
    output::{RawOutput, RustOutput, module_output_path},
    schema::{AstStruct, AstType, LayoutMode, Schema},
    util::extra_data_unit_count,
};

#[derive(Clone, Copy, PartialEq, Eq)]
enum WordOp {
    Raw,
    Node,
    OptNode,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum PayloadKind {
    Raw,
    NodeRaw,
    OptNodeRaw,
    RawNode,
    RawOptNode,
    NodeNode,
    NodeOptNode,
    OptNodeNode,
    OptNodeOptNode,
    SubRange,
    String,
    Span,
    OptStringU64,
    Partial2Strings,
    PartialRaw2OptString,
    PartialRawNoChildren,
    PartialNodeOptNodeSubRange,
    PartialNode2OptNodes,
    PartialOptNodeSubRange,
    PartialRaw,
    PartialNode,
    PartialOptNode,
}

impl PayloadKind {
    fn ident(self) -> syn::Ident {
        let name = match self {
            Self::Raw => "Raw",
            Self::NodeRaw => "NodeRaw",
            Self::OptNodeRaw => "OptNodeRaw",
            Self::RawNode => "RawNode",
            Self::RawOptNode => "RawOptNode",
            Self::NodeNode => "NodeNode",
            Self::NodeOptNode => "NodeOptNode",
            Self::OptNodeNode => "OptNodeNode",
            Self::OptNodeOptNode => "OptNodeOptNode",
            Self::SubRange => "SubRange",
            Self::String => "String",
            Self::Span => "Span",
            Self::OptStringU64 => "OptStringU64",
            Self::Partial2Strings => "Partial2Strings",
            Self::PartialRaw2OptString => "PartialRaw2OptString",
            Self::PartialRawNoChildren => "PartialRawNoChildren",
            Self::PartialNodeOptNodeSubRange => "PartialNodeOptNodeSubRange",
            Self::PartialNode2OptNodes => "PartialNode2OptNodes",
            Self::PartialOptNodeSubRange => "PartialOptNodeSubRange",
            Self::PartialRaw => "PartialRaw",
            Self::PartialNode => "PartialNode",
            Self::PartialOptNode => "PartialOptNode",
        };
        format_ident!("{name}")
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum ExtraOp {
    Raw1,
    Raw2,
    Node,
    OptNode,
    SubRange,
    OptSubRange,
    String,
    OptString,
    Span,
    OptSpan,
}

impl ExtraOp {
    fn ident(self) -> syn::Ident {
        let name = match self {
            Self::Raw1 => "Raw1",
            Self::Raw2 => "Raw2",
            Self::Node => "Node",
            Self::OptNode => "OptNode",
            Self::SubRange => "SubRange",
            Self::OptSubRange => "OptSubRange",
            Self::String => "String",
            Self::OptString => "OptString",
            Self::Span => "Span",
            Self::OptSpan => "OptSpan",
        };
        format_ident!("{name}")
    }

    fn units(self) -> usize {
        match self {
            Self::Raw1 | Self::Node | Self::OptNode => 1,
            Self::Raw2
            | Self::SubRange
            | Self::OptSubRange
            | Self::String
            | Self::OptString
            | Self::Span
            | Self::OptSpan => 2,
        }
    }

    fn has_child_nodes(self) -> bool {
        matches!(
            self,
            Self::Node | Self::OptNode | Self::SubRange | Self::OptSubRange
        )
    }
}

pub fn ast_clone_layout(schema: &Schema) -> RawOutput {
    let mut layouts = Vec::new();
    let mut extra_ops_pool: Vec<ExtraOp> = Vec::new();
    let mut kind_checks = TokenStream::new();
    let mut max_extra_words: usize = 0;
    let mut walk_w0_positions = Vec::new();

    let mut ts_type_root_names = HashSet::new();
    for (type_id, ty) in schema.types.iter().enumerate() {
        let name = match ty {
            AstType::Struct(s) => &s.name,
            AstType::Enum(e) => &e.name,
            _ => continue,
        };
        if is_ts_type_root(name) {
            for kind_name in concrete_node_kinds(type_id.into(), schema) {
                ts_type_root_names.insert(kind_name);
            }
        }
    }
    let mut ts_type_root_kinds = Vec::new();

    let mut kind_index: usize = 0;
    for ty in schema.types.iter() {
        let AstType::Struct(ast) = ty else { continue };
        let kind_ident = format_ident!("{}", ast.name);
        kind_checks.extend(quote!(
            assert!(NodeKind::#kind_ident as usize == #kind_index);
        ));
        if ts_type_root_names.contains(&ast.name) {
            ts_type_root_kinds.push(quote!(NodeKind::#kind_ident));
        }
        kind_index += 1;

        let layout_expr = if ast.layout.mode == LayoutMode::Partial {
            let ops = collect_extra_ops(ast, schema);
            let words: usize = ops.iter().map(|op| op.units()).sum();
            max_extra_words = max_extra_words.max(words);
            assert_eq!(
                words, ast.layout.extra_count,
                "extra_count mismatch for {}",
                ast.name
            );
            let start = u8::try_from(intern_extra_ops(&mut extra_ops_pool, &ops))
                .expect("EXTRA_CLONE_OPS exceeds u8");
            let len = u8::try_from(ops.len()).expect("struct extra ops exceeds u8");
            let words_u8 = u8::try_from(words).expect("struct extra words exceeds u8");
            let (w0, w0_field_index) = encode_partial_w0(ast, schema);
            let w0_pos = if matches!(w0, WordOp::Node | WordOp::OptNode) {
                let w0_field_index = w0_field_index.expect("node w0 must have field index");
                let extra_before_w0 = ast
                    .layout
                    .extra_fields()
                    .take_while(|&(field_index, _)| field_index < w0_field_index)
                    .count();
                u8::try_from(extra_before_w0).expect("extra fields before w0 exceeds u8")
            } else {
                u8::MAX
            };
            walk_w0_positions.push(w0_pos);
            let kind = match w0 {
                WordOp::Raw if ops == [ExtraOp::String, ExtraOp::String] => {
                    PayloadKind::Partial2Strings
                }
                WordOp::Raw if ops == [ExtraOp::Raw2, ExtraOp::OptString] => {
                    PayloadKind::PartialRaw2OptString
                }
                WordOp::Raw if ops.iter().all(|op| !op.has_child_nodes()) => {
                    PayloadKind::PartialRawNoChildren
                }
                WordOp::Node if ops == [ExtraOp::OptNode, ExtraOp::SubRange] => {
                    PayloadKind::PartialNodeOptNodeSubRange
                }
                WordOp::Node
                    if matches!(
                        ops.as_slice(),
                        [
                            ExtraOp::Node | ExtraOp::OptNode,
                            ExtraOp::Node | ExtraOp::OptNode
                        ]
                    ) =>
                {
                    PayloadKind::PartialNode2OptNodes
                }
                WordOp::OptNode if ops == [ExtraOp::SubRange] => {
                    PayloadKind::PartialOptNodeSubRange
                }
                WordOp::Raw => PayloadKind::PartialRaw,
                WordOp::Node => PayloadKind::PartialNode,
                WordOp::OptNode => PayloadKind::PartialOptNode,
            };
            let kind = kind.ident();
            quote!(NodeCloneLayout::partial(PayloadKind::#kind, #start, #len, #words_u8))
        } else {
            walk_w0_positions.push(u8::MAX);
            let kind = encode_full_payload(ast, schema).ident();
            quote!(NodeCloneLayout::full(PayloadKind::#kind))
        };

        layouts.push(layout_expr);
    }

    let extra_op_tokens = extra_ops_pool.iter().map(|op| {
        let ident = op.ident();
        quote!(ExtraFieldOp::#ident)
    });
    let layout_count = layouts.len();

    let tokens = quote! {
        //! Generated by ast_tools. Do not edit.
        #![allow(unused)]

        use crate::NodeKind;
        use crate::native::clone::{ExtraFieldOp, NodeCloneLayout, PayloadKind};

        pub(crate) const MAX_EXTRA_CLONE_WORDS: usize = #max_extra_words;

        pub(crate) const NODE_CLONE_LAYOUTS: [NodeCloneLayout; #layout_count] = [
            #(#layouts),*
        ];

        pub(crate) const EXTRA_CLONE_OPS: &[ExtraFieldOp] = &[
            #(#extra_op_tokens),*
        ];

        /// Concrete `NodeKind`s that root pure TypeScript type subtrees, matching
        /// `Visit::VISIT_TS_TYPES`.
        pub(crate) const TS_TYPE_ROOT_KINDS: &[NodeKind] = &[
            #(#ts_type_root_kinds),*
        ];

        /// For each `NodeKind`, the index in its `EXTRA_CLONE_OPS` slice where
        /// the inline `w0` child appears in schema declaration order (`u8::MAX`
        /// when `w0` is not a child node or the node has a `Full` layout).
        pub(crate) const NODE_WALK_W0_POS: [u8; #layout_count] = [
            #(#walk_w0_positions),*
        ];

        const _: () = {
            assert!(NODE_CLONE_LAYOUTS.len() == NodeKind::COUNT as usize);
            #kind_checks
        };
    };

    RustOutput {
        path: module_output_path(AST_CRATE_PATH, "native", "ast_clone_layout"),
        tokens,
    }
    .into()
}

fn encode_partial_w0(ast: &AstStruct, schema: &Schema) -> (WordOp, Option<usize>) {
    let layout = &ast.layout;
    assert_eq!(
        layout.extra_start_offset(),
        Some(4),
        "partial layout extra_start_offset must be 4 for {}",
        ast.name
    );
    let mut w0_op = WordOp::Raw;
    let mut w0_field_index = None;
    for (field_index, offset, size) in layout.payload_fields() {
        assert!(
            offset + size <= 4,
            "partial payload field exceeds bytes 0..4 in {}.{}",
            ast.name,
            ast.fields[field_index].name
        );
        let field_ty = &schema.types[ast.fields[field_index].type_id];
        if size == 4 {
            assert_eq!(offset, 0);
            w0_op = word_op_for_4byte_field(field_ty, schema, &ast.name);
            w0_field_index = Some(field_index);
        } else {
            assert_scalar_small_field(field_ty, schema, &ast.name);
        }
    }
    (w0_op, w0_field_index)
}

fn encode_full_payload(ast: &AstStruct, schema: &Schema) -> PayloadKind {
    let payload_fields: Vec<_> = ast.layout.payload_fields().collect();

    if let Some(&(field_index, offset, _)) = payload_fields.iter().find(|&&(_, _, size)| size == 8)
    {
        assert_eq!(offset, 0, "8-byte payload field must be at offset 0");
        assert_eq!(
            payload_fields.len(),
            1,
            "8-byte payload field must be the only payload field in {}",
            ast.name
        );
        let field_ty = &schema.types[ast.fields[field_index].type_id];
        return match field_ty {
            AstType::SubRange(_) => PayloadKind::SubRange,
            AstType::Primitive(p) if matches!(p.name, "AstUtf8" | "AstWtf8") => PayloadKind::String,
            AstType::Primitive(p) if p.name == "Span" => PayloadKind::Span,
            AstType::Primitive(p) if matches!(p.name, "f64" | "u64") => PayloadKind::Raw,
            AstType::Option(opt) if schema.types[opt.inner_type_id].name() == "AstUtf8" => {
                PayloadKind::OptStringU64
            }
            _ => panic!(
                "unsupported 8-byte payload field `{}` in `{}`",
                field_ty.name(),
                ast.name
            ),
        };
    }

    let mut w0_op = WordOp::Raw;
    let mut w1_op = WordOp::Raw;
    let mut w0_field_index = None;
    let mut w1_field_index = None;
    for (field_index, offset, size) in payload_fields {
        let field_ty = &schema.types[ast.fields[field_index].type_id];
        if size == 4 {
            let op = word_op_for_4byte_field(field_ty, schema, &ast.name);
            match offset {
                0 => {
                    w0_op = op;
                    w0_field_index = Some(field_index);
                }
                4 => {
                    w1_op = op;
                    w1_field_index = Some(field_index);
                }
                _ => panic!("unaligned 4-byte payload field in {}", ast.name),
            }
        } else {
            assert_scalar_small_field(field_ty, schema, &ast.name);
        }
    }
    if matches!(w0_op, WordOp::Node | WordOp::OptNode)
        && matches!(w1_op, WordOp::Node | WordOp::OptNode)
    {
        assert!(
            w0_field_index < w1_field_index,
            "full struct `{}` reordered payload node fields; update walk ordering",
            ast.name
        );
    }

    match (w0_op, w1_op) {
        (WordOp::Raw, WordOp::Raw) => PayloadKind::Raw,
        (WordOp::Node, WordOp::Raw) => PayloadKind::NodeRaw,
        (WordOp::OptNode, WordOp::Raw) => PayloadKind::OptNodeRaw,
        (WordOp::Raw, WordOp::Node) => PayloadKind::RawNode,
        (WordOp::Raw, WordOp::OptNode) => PayloadKind::RawOptNode,
        (WordOp::Node, WordOp::Node) => PayloadKind::NodeNode,
        (WordOp::Node, WordOp::OptNode) => PayloadKind::NodeOptNode,
        (WordOp::OptNode, WordOp::Node) => PayloadKind::OptNodeNode,
        (WordOp::OptNode, WordOp::OptNode) => PayloadKind::OptNodeOptNode,
    }
}

fn word_op_for_4byte_field(field_ty: &AstType, schema: &Schema, struct_name: &str) -> WordOp {
    match field_ty {
        AstType::Struct(_) | AstType::Enum(_) => WordOp::Node,
        AstType::Option(opt) => match &schema.types[opt.inner_type_id] {
            AstType::Struct(_) | AstType::Enum(_) => WordOp::OptNode,
            inner => panic!(
                "unsupported 4-byte Option<{}> payload field in `{struct_name}`",
                inner.name()
            ),
        },
        AstType::Primitive(p)
            if matches!(p.name, "u32" | "i32") || schema.repr_sizes.contains_key(p.name) =>
        {
            WordOp::Raw
        }
        _ => panic!(
            "unsupported 4-byte payload field `{}` in `{struct_name}`",
            field_ty.name()
        ),
    }
}

fn assert_scalar_small_field(field_ty: &AstType, schema: &Schema, struct_name: &str) {
    let ok = matches!(
        field_ty,
        AstType::Primitive(p)
            if matches!(p.name, "bool" | "u8" | "i8" | "u16" | "i16")
                || schema.repr_sizes.contains_key(p.name)
    );
    assert!(
        ok,
        "unsupported small payload field `{}` in `{struct_name}`",
        field_ty.name()
    );
}

fn collect_extra_ops(ast: &AstStruct, schema: &Schema) -> Vec<ExtraOp> {
    let mut ops = Vec::new();
    let mut cursor = 0usize;
    for (field_index, extra_index) in ast.layout.extra_fields() {
        assert_eq!(
            extra_index, cursor,
            "non-contiguous extra_data index in {}.{}",
            ast.name, ast.fields[field_index].name
        );
        let field_ty = &schema.types[ast.fields[field_index].type_id];
        let op = match field_ty {
            AstType::Struct(_) | AstType::Enum(_) => ExtraOp::Node,
            AstType::SubRange(_) => ExtraOp::SubRange,
            AstType::Option(opt) => match &schema.types[opt.inner_type_id] {
                AstType::Struct(_) | AstType::Enum(_) => ExtraOp::OptNode,
                AstType::SubRange(_) => ExtraOp::OptSubRange,
                AstType::Primitive(p) if p.name == "AstUtf8" => ExtraOp::OptString,
                AstType::Primitive(p) if p.name == "Span" => ExtraOp::OptSpan,
                AstType::Primitive(p) if p.name == "ImportPhase" => ExtraOp::Raw1,
                inner => panic!(
                    "unsupported extra_data Option<{}> in `{}`",
                    inner.name(),
                    ast.name
                ),
            },
            AstType::Primitive(p) => match p.name {
                "AstUtf8" | "AstWtf8" => ExtraOp::String,
                "Span" => ExtraOp::Span,
                "f64" | "u64" => ExtraOp::Raw2,
                "bool" => ExtraOp::Raw1,
                name if schema.repr_sizes.contains_key(name) => ExtraOp::Raw1,
                name => panic!(
                    "unsupported extra_data primitive `{name}` in `{}`",
                    ast.name
                ),
            },
        };
        assert_eq!(
            op.units(),
            extra_data_unit_count(field_ty, schema),
            "extra unit count mismatch for {}.{}",
            ast.name,
            ast.fields[field_index].name
        );
        cursor += op.units();
        ops.push(op);
    }
    ops
}

/// Reuses an existing contiguous subslice in `pool` when identical extra-op
/// sequences appear across multiple AST structs.
fn intern_extra_ops(pool: &mut Vec<ExtraOp>, ops: &[ExtraOp]) -> usize {
    if ops.is_empty() {
        return 0;
    }
    if let Some(pos) = pool.windows(ops.len()).position(|window| window == ops) {
        return pos;
    }
    let start = pool.len();
    pool.extend_from_slice(ops);
    start
}
