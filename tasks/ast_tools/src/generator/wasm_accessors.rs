use convert_case::{Case, Casing};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use super::{
    ast_builder::enum_builders, ast_property::generate_property_for_enum,
    ast_visitor::should_visit_type, wasm_plugin_sdk::SDK_CRATE_PATH,
};
use crate::{
    output::{RawOutput, RustOutput, output_path},
    schema::{AstType, Schema},
    util::safe_ident,
};

pub(super) const PROVIDER_CRATE_PATH: &str = "swc_ecma_ast_provider";

pub fn wasm_accessors(schema: &Schema) -> [RawOutput; 4] {
    let builders = enum_builders(schema);
    let mut provider_nodes = TokenStream::new();
    let mut sdk_nodes = TokenStream::new();
    let mut variant_accessors = TokenStream::new();
    for ty in &schema.types {
        let ast = match ty {
            AstType::Struct(ast) => ast,
            AstType::Enum(ast) => {
                variant_accessors.extend(generate_property_for_enum(ast, schema));
                continue;
            }
            _ => continue,
        };
        let node = format_ident!("{}", ast.name);
        let snake = ast.name.to_case(Case::Snake);
        let builder = safe_ident(&snake);
        let export_builder = format_ident!("ast_build_{snake}");
        let mut provider_fields = Vec::new();
        let mut sdk_fields = Vec::new();
        for field in &ast.fields {
            let field_name = &field.name;
            let getter_name = field_name.to_case(Case::Snake);
            let getter = safe_ident(&getter_name);
            let arg = format_ident!("{field_name}");
            let setter = format_ident!("set_{}", arg);
            let export_getter = format_ident!("ast_{snake}_get_{}", getter);
            let export_setter = format_ident!("ast_{snake}_{}", setter);
            let provider_ty = schema.types[field.type_id].repr_ident(schema);
            provider_fields.push(quote!(
                #arg: #provider_ty, #getter => #export_getter, #setter => #export_setter;
            ));
            let sdk_ty = schema.types[field.type_id].branded_repr_ident(schema);
            sdk_fields.push(quote!(
                #arg: #sdk_ty, #provider_ty, #getter => #export_getter, #setter => #export_setter;
            ));
        }
        provider_nodes.extend(quote! {
            wasm_node! { #node, #builder => #export_builder; #(#provider_fields)* }
        });
        sdk_nodes.extend(quote! {
            wasm_node! { B, #node, #builder => #export_builder; #(#sdk_fields)* }
        });
    }

    let scalars = schema
        .scalar_enums
        .iter()
        .map(|scalar| format_ident!("{}", scalar.name))
        .collect::<Vec<_>>();
    let handles = schema.types.iter().filter_map(|ty| match ty {
        AstType::Struct(ast) => {
            let name = format_ident!("{}", ast.name);
            Some(quote!(#name<B>))
        }
        AstType::Enum(ast) => {
            let name = format_ident!("{}", ast.name);
            Some(quote!(#name<B>))
        }
        _ => None,
    });
    let scalar_enums = quote! {
        wasm_enum!(#(#scalars),*);
    };
    let node_wires = quote! {
        #(
            impl<B> Wire for #handles {
                type Raw = u32;

                fn encode(self) -> u32 {
                    self.node_id().index() as u32
                }

                fn decode(raw: u32) -> Self {
                    // SAFETY: Both sides use typed handles from the same AST.
                    unsafe {
                        Self::from_node_id_unchecked(NodeId::from_raw_unchecked_for(raw))
                    }
                }
            }

            impl<B> OptionalWire for #handles {
                const NONE: u32 = u32::MAX;
            }
        )*
    };

    [
        RustOutput {
            path: output_path(PROVIDER_CRATE_PATH, "wasm_accessors"),
            tokens: quote! {
                #scalar_enums
                #node_wires
                #provider_nodes
            },
        }
        .into(),
        RustOutput {
            path: output_path(SDK_CRATE_PATH, "wasm_accessors"),
            tokens: quote! {
                #scalar_enums
                #node_wires
                #sdk_nodes
            },
        }
        .into(),
        RustOutput {
            path: output_path(SDK_CRATE_PATH, "wasm_ast_variants"),
            tokens: quote! {
                #![allow(clippy::too_many_arguments)]
                use crate::*;

                impl<B> Ast<'_, B> {
                    #(#builders)*
                }
                #variant_accessors
            },
        }
        .into(),
        RustOutput {
            path: output_path(PROVIDER_CRATE_PATH, "wasm_walk"),
            tokens: wasm_walk(schema),
        }
        .into(),
    ]
}

fn wasm_walk(schema: &Schema) -> TokenStream {
    let arms = schema.types.iter().filter_map(|ty| {
        let AstType::Struct(ast) = ty else {
            return None;
        };
        let ty = format_ident!("{}", ast.name);
        let children: TokenStream = ast
            .fields
            .iter()
            .filter(|field| should_visit_type(field.type_id, schema))
            .map(|field| {
                let getter = safe_ident(&field.name.to_case(Case::Snake));
                walk_child(
                    &schema.types[field.type_id],
                    schema,
                    quote!(node.#getter(ast)),
                )
            })
            .collect();
        if children.is_empty() {
            return Some(quote!(NodeKind::#ty => {}));
        }
        Some(quote! {
            NodeKind::#ty => {
                let node = unsafe { #ty::from_node_id_unchecked(id) };
                #children
            }
        })
    });

    quote! {
        use swc_next_ecma_ast::{wasm_plugin::storage, *};

        pub(crate) fn walk(ast: &Ast<'_>, visit: &mut impl FnMut(NodeKind, NodeId)) {
            /// Dispatch on concrete nodes so each edge uses the same recursive loop.
            #[inline(never)]
            fn walk(ast: &Ast<'_>, id: NodeId, visit: &mut impl FnMut(NodeKind, NodeId)) {
                let kind = unsafe { storage::node_kind_unchecked(ast, id) };
                visit(kind, id);
                match kind {
                    #(#arms)*
                }
            }
            walk(ast, storage::root(ast), visit);
        }
    }
}

fn walk_child(ty: &AstType, schema: &Schema, node: TokenStream) -> TokenStream {
    match ty {
        AstType::Struct(_) | AstType::Enum(_) => quote!(walk(ast, #node.node_id(), visit);),
        AstType::Option(ty) => {
            let walk = walk_child(&schema.types[ty.inner_type_id], schema, quote!(child));
            quote! {
                if let Some(child) = #node {
                    #walk
                }
            }
        }
        AstType::SubRange(ty) => {
            let walk = walk_child(&schema.types[ty.inner_type_id], schema, quote!(child));
            quote! {
                for slot in #node.iter() {
                    let child = ast.get_node_in_sub_range(slot);
                    #walk
                }
            }
        }
        AstType::Primitive(_) => unreachable!("non-node field in Wasm walker"),
    }
}
