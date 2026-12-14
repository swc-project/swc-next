use super::ast_node::node_kind_access;
use std::collections::HashSet;

use convert_case::{Case, Casing};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use super::ast_node::concrete_node_kinds;
use super::ast_payload::{direct_payload_field, direct_to_raw, payload_member, raw_to_direct};
use crate::{
    AST_CRATE_PATH,
    output::{RawOutput, RustOutput, output_path},
    schema::{AstEnum, AstStruct, AstStructField, AstType, Layout, Schema},
    util::{
        extra_data_unit_count, generate_extra_data_to_field, generate_field_to_extra_data,
        generate_field_to_u32, generate_field_to_u64, generate_u32_to_field, generate_u64_to_field,
        safe_ident,
    },
};

pub fn ast_property(schema: &Schema) -> RawOutput {
    let struct_impls = schema.types.iter().filter_map(|ty| match ty {
        AstType::Struct(ast) => Some(generate_property_for_struct(ast, schema)),
        _ => None,
    });
    let enum_impls = schema.types.iter().filter_map(|ty| match ty {
        AstType::Enum(ast) => Some(generate_property_for_enum(ast, schema)),
        _ => None,
    });

    let output = quote! {
        #![allow(
            unused,
            clippy::useless_conversion,
            clippy::identity_op,
            clippy::erasing_op,
            clippy::let_and_return
        )]
        use crate::*;

        #[cfg(not(all(target_arch = "wasm32", feature = "wasm_plugin")))]
        mod native {
            use crate::*;
            use swc_next_allocator::Idx;

            #(#struct_impls)*
        }

        #(#enum_impls)*
    };

    RustOutput {
        path: output_path(AST_CRATE_PATH, "ast_property"),
        tokens: output,
    }
    .into()
}

fn generate_property_for_struct(ast: &AstStruct, schema: &Schema) -> TokenStream {
    let name = format_ident!("{}", ast.name);

    let mut field_getters = TokenStream::new();
    let mut field_setters = TokenStream::new();

    generate_flags_property_accessors(
        ast,
        schema,
        &mut field_getters,
        &mut field_setters,
        &ast.layout,
    );
    generate_inline_property_accessors(
        ast,
        schema,
        &mut field_getters,
        &mut field_setters,
        &ast.layout,
    );
    generate_extra_data_property_accessors(
        ast,
        schema,
        &mut field_getters,
        &mut field_setters,
        &ast.layout,
    );

    quote! {
        impl<B> #name<B> {
            #field_getters
            #field_setters
        }
    }
}

/// Generate getters/setters for bit-packed fields stored in NodeData::flags.
fn generate_flags_property_accessors(
    ast: &AstStruct,
    schema: &Schema,
    field_getters: &mut TokenStream,
    field_setters: &mut TokenStream,
    layout: &Layout,
) {
    for (field_idx, shift, mask) in layout.flags_fields() {
        let field = &ast.fields[field_idx];
        let field_name = format_ident!("{}", field.name);
        let field_ty = &schema.types[field.type_id];
        let getter_name = safe_ident(&field.name.to_case(Case::Snake));
        let ret_ty = field_ty.branded_repr_ident(schema);

        assert!(
            field.attrs.invalidates.is_empty(),
            "flags fields do not support invalidations"
        );
        let raw_expr = if shift == 0 {
            quote!(unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } & #mask)
        } else {
            quote!((unsafe { *ast.nodes.flags_unchecked(self.0.into_raw()) } >> #shift) & #mask)
        };
        let read_expr = match field_ty {
            AstType::Primitive(p) if p.name == "bool" => quote!((#raw_expr) != 0),
            AstType::Primitive(_) => {
                quote!(unsafe { std::mem::transmute::<u8, #ret_ty>(#raw_expr) })
            }
            _ => unreachable!("unexpected flags field type"),
        };

        field_getters.extend(quote! {
            #[inline]
            pub fn #getter_name<'a>(self, ast: &Ast<'a, B>) -> #ret_ty {
                #read_expr
            }
        });

        let setter_name = format_ident!("set_{}", field_name);
        let clear_mask = !(mask << shift);
        let shifted_val = if shift == 0 {
            quote!(#field_name as u8)
        } else {
            quote!((#field_name as u8) << #shift)
        };
        field_setters.extend(quote! {
            #[inline]
            pub fn #setter_name<'a>(self, ast: &mut Ast<'a, B>, #field_name: #ret_ty) {
                let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0.into_raw()) };
                *slot = (*slot & #clear_mask) | #shifted_val;
            }
        });
    }
}

/// Generate getters/setters for fields stored in NodePayload.
fn generate_inline_property_accessors(
    ast: &AstStruct,
    schema: &Schema,
    field_getters: &mut TokenStream,
    field_setters: &mut TokenStream,
    layout: &Layout,
) {
    for (field_idx, _, byte_size) in layout.payload_fields() {
        let field = &ast.fields[field_idx];
        let field_name = format_ident!("{}", field.name);
        let field_ty = &schema.types[field.type_id];
        let getter_name = safe_ident(&field.name.to_case(Case::Snake));
        let ret_ty = field_ty.branded_repr_ident(schema);

        let member = payload_member(ast);
        let stored_field = safe_ident(&field.name);
        let read_expr = generate_inline_read(field_ty, schema, &member, &stored_field, byte_size);
        field_getters.extend(quote! {
            #[inline]
            pub fn #getter_name<'a>(self, ast: &Ast<'a, B>) -> #ret_ty {
                #read_expr
            }
        });

        let setter_name = format_ident!("set_{}", field_name);
        let invalidations = generate_invalidations(field);
        let write_expr = generate_inline_write(
            field_ty,
            &field_name,
            &member,
            &stored_field,
            byte_size,
            schema,
            invalidations,
        );
        field_setters.extend(quote! {
            #[inline]
            pub fn #setter_name<'a>(self, ast: &mut Ast<'a, B>, #field_name: #ret_ty) {
                #write_expr
            }
        });
    }
}

/// Generate a read from a concrete inline payload field.
fn generate_inline_read(
    field_ty: &AstType,
    schema: &Schema,
    member: &syn::Ident,
    stored_field: &syn::Ident,
    byte_size: usize,
) -> TokenStream {
    if direct_payload_field(field_ty, schema) {
        return raw_to_direct(
            field_ty,
            quote!(unsafe { ast.nodes.data_unchecked(self.0.into_raw()).#member.#stored_field }),
        );
    }
    let extract_expr = generate_extract_bits(member, stored_field, byte_size);
    let cast_expr = if byte_size == std::mem::size_of::<u64>() {
        generate_u64_to_field(field_ty, schema)
    } else {
        generate_u32_to_field(field_ty, schema)
    };

    quote! {
        #extract_expr
        #cast_expr
    }
}

/// Load an inline field in its stored width.
fn generate_extract_bits(
    member: &syn::Ident,
    stored_field: &syn::Ident,
    byte_size: usize,
) -> TokenStream {
    if byte_size == std::mem::size_of::<u64>() {
        return quote! {
            let raw = unsafe { ast.nodes.data_unchecked(self.0.into_raw()).#member.#stored_field };
        };
    }

    if byte_size == 4 {
        quote! {
            let raw = unsafe { ast.nodes.data_unchecked(self.0.into_raw()).#member.#stored_field };
        }
    } else {
        quote! {
            let raw = unsafe { ast.nodes.data_unchecked(self.0.into_raw()).#member.#stored_field as u32 };
        }
    }
}

/// Generate a direct write to an inline payload field.
fn generate_inline_write(
    field_ty: &AstType,
    field_name: &syn::Ident,
    member: &syn::Ident,
    stored_field: &syn::Ident,
    byte_size: usize,
    schema: &Schema,
    invalidations: TokenStream,
) -> TokenStream {
    if direct_payload_field(field_ty, schema) {
        let change_guard = if invalidations.is_empty() {
            TokenStream::new()
        } else {
            assert!(matches!(field_ty, AstType::Primitive(primitive) if primitive.name == "f64"));
            quote! {
                if unsafe { ast.nodes.data_unchecked(self.0.into_raw()).#member.#stored_field }.to_bits()
                    == #field_name.to_bits() {
                    return;
                }
            }
        };
        let raw_val = direct_to_raw(field_ty, quote!(#field_name));
        return quote! {
            #change_guard
            unsafe { ast.nodes.data_mut_unchecked(self.0.into_raw()).#member.#stored_field = #raw_val; }
            #invalidations
        };
    }
    let insert_expr = if byte_size >= 4 {
        quote! {
            unsafe { ast.nodes.data_mut_unchecked(self.0.into_raw()).#member.#stored_field = field_val; }
        }
    } else {
        quote! {
            unsafe { ast.nodes.data_mut_unchecked(self.0.into_raw()).#member.#stored_field = field_val as _; }
        }
    };
    let change_guard = (!invalidations.is_empty()).then(|| {
        let extract_expr = generate_extract_bits(member, stored_field, byte_size);
        quote! {
            #extract_expr
            if raw == field_val {
                return;
            }
        }
    });

    if byte_size == std::mem::size_of::<u64>() {
        let to_u64 = generate_field_to_u64(field_ty, field_name, schema);
        quote! {
            let field_val: u64 = #to_u64;
            #change_guard
            #insert_expr
            #invalidations
        }
    } else {
        let to_u32 = generate_field_to_u32(field_ty, field_name, quote!(ast), schema);
        quote! {
            let field_val: u32 = #to_u32;
            #change_guard
            #insert_expr
            #invalidations
        }
    }
}

/// Generate getters/setters for fields stored in extra data.
fn generate_extra_data_property_accessors(
    ast: &AstStruct,
    schema: &Schema,
    field_getters: &mut TokenStream,
    field_setters: &mut TokenStream,
    layout: &Layout,
) {
    let member = payload_member(ast);
    for (field_index, offset) in layout.extra_fields() {
        let field = &ast.fields[field_index];
        let field_name = format_ident!("{}", field.name);
        let field_ty = &schema.types[field.type_id].branded_repr_ident(schema);
        let unit_count = extra_data_unit_count(&schema.types[field.type_id], schema);
        let data = if unit_count == 2 {
            quote!(ast.read_extra_data(offset))
        } else {
            quote!(ast.extra_data.get_unchecked(offset))
        };
        let read_expr = generate_extra_data_to_field(&schema.types[field.type_id], data, schema);
        let getter_name = safe_ident(&field.name.to_case(Case::Snake));
        let offset_expr = generate_extra_data_offset(offset, &member, unit_count);

        field_getters.extend(quote! {
            #[inline]
            pub fn #getter_name<'a>(self, ast: &Ast<'a, B>) -> #field_ty {
                #offset_expr
                unsafe {
                    #read_expr
                }
            }
        });

        field_setters.extend(generate_extra_data_setter(
            field,
            &field_name,
            field_ty,
            offset,
            &member,
            schema,
        ));
    }
}

fn generate_extra_data_offset(
    field_offset: usize,
    member: &syn::Ident,
    unit_count: usize,
) -> TokenStream {
    let bounds_check = if unit_count == 1 {
        quote!(offset < ast.extra_data.len())
    } else {
        quote!(offset + #unit_count <= ast.extra_data.len())
    };
    quote! {
        let start = unsafe { ast.nodes.data_unchecked(self.0.into_raw()).#member.extra_data_start.index() };
        let offset = unsafe { start.unchecked_add(#field_offset) };
        debug_assert!(#bounds_check);
        let offset = ExtraDataId::from_usize_unchecked(offset);
    }
}

fn generate_extra_data_setter(
    field: &AstStructField,
    field_name: &syn::Ident,
    field_ty: &TokenStream,
    offset: usize,
    member: &syn::Ident,
    schema: &Schema,
) -> TokenStream {
    let value =
        generate_field_to_extra_data(&schema.types[field.type_id], quote!(#field_name), schema);
    let setter_name = format_ident!("set_{}", field_name);
    let invalidations = generate_invalidations(field);
    let unit_count = extra_data_unit_count(&schema.types[field.type_id], schema);
    let extra_offset = generate_extra_data_offset(offset, member, unit_count);
    let read = if unit_count == 2 {
        quote!(ast.read_extra_data(offset))
    } else {
        quote!(*ast.extra_data.get_unchecked(offset))
    };
    let write = |value: TokenStream| {
        if unit_count == 2 {
            quote!(ast.write_extra_data(offset, #value);)
        } else {
            quote!(*ast.extra_data.get_unchecked_mut(offset) = #value;)
        }
    };
    if invalidations.is_empty() {
        let write = write(value);
        return quote! {
            #[inline]
            pub fn #setter_name<'a>(self, ast: &mut Ast<'a, B>, #field_name: #field_ty) {
                #extra_offset
                unsafe { #write }
            }
        };
    }
    let write = write(quote!(field_value));
    let unchanged = if unit_count == 2 {
        quote!(
            unsafe { previous.units }.map(ExtraDataUnit::raw)
                == unsafe { field_value.units }.map(ExtraDataUnit::raw)
        )
    } else {
        quote!(previous.raw() == field_value.raw())
    };
    quote! {
        #[inline]
        pub fn #setter_name<'a>(self, ast: &mut Ast<'a, B>, #field_name: #field_ty) {
            let field_value = #value;
            #extra_offset
            let previous = unsafe {
                #read
            };
            if #unchanged {
                return;
            }
            unsafe {
                #write
            };
            #invalidations
        }
    }
}

fn generate_invalidations(field: &AstStructField) -> TokenStream {
    let invalidations = field.attrs.invalidates.iter().map(|target| {
        let setter_name = format_ident!("set_{target}");
        quote! {
            self.#setter_name(ast, None);
        }
    });
    quote!(#(#invalidations)*)
}

pub(super) fn generate_property_for_enum(ast: &AstEnum, schema: &Schema) -> TokenStream {
    let name = format_ident!("{}", ast.name);
    let node_kind = node_kind_access(quote!(ast), quote!(self.0));
    let has_contextual_variants = ast.name == "ExportDefaultDeclarationKind";

    let mut is_variant = TokenStream::new();
    let mut as_variant = TokenStream::new();
    let mut classified_node_kinds = HashSet::new();

    for variant in ast.variants.iter() {
        let is_fn_name = format_ident!("is_{}", variant.name.to_case(Case::Snake));
        let node_kind_names = concrete_node_kinds(variant.type_id.unwrap(), schema);
        let node_kinds: Vec<_> = node_kind_names
            .iter()
            .map(|name| format_ident!("{name}"))
            .collect();
        let kind_check = if has_contextual_variants {
            generate_contextual_variant_check(&variant.name, &node_kinds)
        } else {
            if let [node_kind] = node_kinds.as_slice() {
                quote!(ast.node_kind(self.0) == NodeKind::#node_kind)
            } else {
                quote!(matches!(ast.node_kind(self.0), #(NodeKind::#node_kinds)|*))
            }
        };
        let kind_load = has_contextual_variants.then(|| quote!(let kind = #node_kind;));
        is_variant.extend(quote! {
            #[inline]
            pub fn #is_fn_name(self, ast: &Ast<'_, B>) -> bool {
                #kind_load
                #kind_check
            }
        });

        let as_fn_name = format_ident!("as_{}", variant.name.to_case(Case::Snake));
        let variant_type = schema.types[variant.type_id.unwrap()].repr_ident(schema);
        let variant_branded_type =
            schema.types[variant.type_id.unwrap()].branded_repr_ident(schema);
        let classified_kinds: Vec<_> = node_kind_names
            .into_iter()
            .filter(|node_kind| classified_node_kinds.insert(node_kind.clone()))
            .map(|node_kind| format_ident!("{node_kind}"))
            .collect();
        let classified_check = if has_contextual_variants {
            generate_contextual_variant_check(&variant.name, &classified_kinds)
        } else {
            quote!(matches!(kind, #(NodeKind::#classified_kinds)|*))
        };
        as_variant.extend(quote! {
            #[inline]
            pub fn #as_fn_name(self, ast: &Ast<'_, B>) -> Option<#variant_branded_type> {
                let kind = #node_kind;
                if #classified_check {
                    Some(#variant_type(self.0))
                } else {
                    None
                }
            }
        });
    }

    quote! {
        impl<B> #name<B> {
            #is_variant
            #as_variant
        }
    }
}

fn generate_contextual_variant_check(variant_name: &str, node_kinds: &[syn::Ident]) -> TokenStream {
    match variant_name {
        "Expr" => {
            let plain_node_kinds = node_kinds
                .iter()
                .filter(|node_kind| node_kind != &"Function" && node_kind != &"Class");
            quote! {
                match kind {
                    #(NodeKind::#plain_node_kinds => true,)*
                    NodeKind::Function => {
                        let function = Function(self.0);
                        function.function_type(ast) != FunctionType::FunctionDeclaration
                    }
                    NodeKind::Class => {
                        let class = Class(self.0);
                        class.class_type(ast) != ClassType::ClassDeclaration
                    }
                    _ => false,
                }
            }
        }
        "Function" => quote! {
            if kind == NodeKind::Function {
                let function = Function(self.0);
                function.function_type(ast) == FunctionType::FunctionDeclaration
            } else {
                false
            }
        },
        "Class" => quote! {
            if kind == NodeKind::Class {
                let class = Class(self.0);
                class.class_type(ast) == ClassType::ClassDeclaration
            } else {
                false
            }
        },
        _ => quote!(matches!(kind, #(NodeKind::#node_kinds)|*)),
    }
}
