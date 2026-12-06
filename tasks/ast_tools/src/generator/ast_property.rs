use std::collections::HashSet;

use convert_case::{Case, Casing};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use super::ast_node::concrete_node_kinds;
use super::ast_payload::{direct_payload_field, payload_member};
use crate::{
    AST_CRATE_PATH,
    output::{RawOutput, RustOutput, output_path},
    schema::{AstEnum, AstStruct, AstStructField, AstType, CompactExtra, Layout, Schema},
    util::{
        extra_data_unit_count, generate_extra_data_to_field, generate_field_to_extra_data,
        generate_field_to_u32, generate_field_to_u64, generate_u32_to_field, generate_u64_to_field,
        safe_ident,
    },
};

pub fn ast_property(schema: &Schema) -> RawOutput {
    let mut impls = TokenStream::new();
    for ty in schema.types.iter() {
        match ty {
            AstType::Struct(ast_struct) => {
                impls.extend(generate_property_for_struct(ast_struct, schema))
            }
            AstType::Enum(ast_enum) => impls.extend(generate_property_for_enum(ast_enum, schema)),
            _ => continue,
        };
    }

    let output = quote! {
            #![allow(unused, clippy::useless_conversion, clippy::identity_op, clippy::erasing_op, clippy::let_and_return)]
            use crate::*;
            use swc_next_allocator::Idx;

            #impls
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
        impl #name {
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
        let ret_ty = field_ty.repr_ident(schema);

        assert!(
            field.attrs.invalidates.is_empty(),
            "flags fields do not support invalidations"
        );
        let raw_expr = if shift == 0 {
            quote!(unsafe { *ast.nodes.flags_unchecked(self.0) } & #mask)
        } else {
            quote!((unsafe { *ast.nodes.flags_unchecked(self.0) } >> #shift) & #mask)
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
            pub fn #getter_name<'a>(self, ast: &crate::Ast<'a>) -> #ret_ty {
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
            pub fn #setter_name<'a>(self, ast: &mut crate::Ast<'a>, #field_name: #ret_ty) {
                let slot = unsafe { ast.nodes.flags_mut_unchecked(self.0) };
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
        let ret_ty = field_ty.repr_ident(schema);

        let member = payload_member(ast);
        let stored_field = safe_ident(&field.name);
        let read_expr = generate_inline_read(field_ty, schema, &member, &stored_field, byte_size);
        field_getters.extend(quote! {
            #[inline]
            pub fn #getter_name<'a>(self, ast: &crate::Ast<'a>) -> #ret_ty {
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
            pub fn #setter_name<'a>(self, ast: &mut crate::Ast<'a>, #field_name: #ret_ty) {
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
        return quote! {
            unsafe { ast.nodes.data_unchecked(self.0).#member.#stored_field }
        };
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
            let raw = unsafe { ast.nodes.data_unchecked(self.0).#member.#stored_field };
        };
    }

    if byte_size == 4 {
        quote! {
            let raw = unsafe { ast.nodes.data_unchecked(self.0).#member.#stored_field };
        }
    } else {
        quote! {
            let raw = unsafe { ast.nodes.data_unchecked(self.0).#member.#stored_field as u32 };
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
                if unsafe { ast.nodes.data_unchecked(self.0).#member.#stored_field }.to_bits()
                    == #field_name.to_bits() {
                    return;
                }
            }
        };
        return quote! {
            #change_guard
            unsafe { ast.nodes.data_mut_unchecked(self.0).#member.#stored_field = #field_name; }
            #invalidations
        };
    }
    let insert_expr = if byte_size >= 4 {
        quote! {
            unsafe { ast.nodes.data_mut_unchecked(self.0).#member.#stored_field = field_val; }
        }
    } else {
        quote! {
            unsafe { ast.nodes.data_mut_unchecked(self.0).#member.#stored_field = field_val as _; }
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

/// Generate getters/setters for compact inline-or-extra fields.
fn generate_compact_extra_property_accessors(
    ast: &AstStruct,
    schema: &Schema,
    field_getters: &mut TokenStream,
    field_setters: &mut TokenStream,
    layout: &Layout,
    compact: CompactExtra,
) {
    let member = payload_member(ast);
    let extra_index = |target_field: usize| {
        layout
            .extra_fields()
            .find(|&(idx, _)| idx == target_field)
            .expect("compact field must be an extra field")
            .1
    };

    match compact {
        CompactExtra::InlineWhenAbsent {
            flag_shift,
            absent_field,
            inline_field,
        } => {
            let spill_bit = 1u8 << flag_shift;
            let absent_offset = extra_index(absent_field);
            let inline_offset = extra_index(inline_field);

            let absent = &ast.fields[absent_field];
            let absent_ty = &schema.types[absent.type_id];
            let absent_ret = absent_ty.repr_ident(schema);
            let absent_getter = safe_ident(&absent.name.to_case(Case::Snake));
            let absent_setter = format_ident!("set_{}", absent.name);
            let absent_param = format_ident!("{}", absent.name);
            let absent_read = generate_extra_data_to_field(
                absent_ty,
                quote!(ast.extra_data.get_unchecked(offset)),
                schema,
            );
            let absent_write =
                generate_field_to_extra_data(absent_ty, quote!(#absent_param), schema);

            let inline = &ast.fields[inline_field];
            let inline_ty = &schema.types[inline.type_id];
            let inline_ret = inline_ty.repr_ident(schema);
            let inline_getter = safe_ident(&inline.name.to_case(Case::Snake));
            let inline_setter = format_ident!("set_{}", inline.name);
            let inline_param = format_ident!("{}", inline.name);
            let inline_from_raw = generate_u32_to_field(inline_ty, schema);
            let inline_to_raw =
                generate_field_to_u32(inline_ty, &inline_param, quote!(ast), schema);
            let inline_read = generate_extra_data_to_field(
                inline_ty,
                quote!(ast.extra_data.get_unchecked(offset)),
                schema,
            );
            let inline_write =
                generate_field_to_extra_data(inline_ty, quote!(#inline_param), schema);

            let spill_units = if absent_offset == 0 && inline_offset == 1 {
                quote!([
                    #absent_write,
                    ExtraDataUnit { word: raw_inline },
                ])
            } else {
                assert_eq!((inline_offset, absent_offset), (0, 1));
                quote!([
                    ExtraDataUnit { word: raw_inline },
                    #absent_write,
                ])
            };

            let absent_extra_offset = generate_extra_data_offset(absent_offset, &member, 1);
            let inline_extra_offset = generate_extra_data_offset(inline_offset, &member, 1);

            for (field_index, _) in layout.extra_fields() {
                if field_index == absent_field {
                    field_getters.extend(quote! {
                        #[inline]
                        pub fn #absent_getter<'a>(self, ast: &crate::Ast<'a>) -> #absent_ret {
                            if (unsafe { *ast.nodes.flags_unchecked(self.0) } & #spill_bit) == 0 {
                                return None;
                            }
                            #absent_extra_offset
                            unsafe { #absent_read }
                        }
                    });
                    field_setters.extend(quote! {
                        #[inline]
                        pub fn #absent_setter<'a>(self, ast: &mut crate::Ast<'a>, #absent_param: #absent_ret) {
                            #[cold]
                            #[inline(never)]
                            fn spill<'a>(id: NodeId, ast: &mut crate::Ast<'a>, #absent_param: #absent_ret) {
                                let raw_inline = unsafe {
                                    ast.nodes.data_unchecked(id).#member.extra_data_start.raw()
                                };
                                let extra = ast.add_extra_data_slice(&#spill_units);
                                unsafe {
                                    *ast.nodes.flags_mut_unchecked(id) |= #spill_bit;
                                    ast.nodes.data_mut_unchecked(id).#member.extra_data_start = extra;
                                }
                            }
                            if (unsafe { *ast.nodes.flags_unchecked(self.0) } & #spill_bit) == 0 {
                                if #absent_param.is_some() {
                                    spill(self.0, ast, #absent_param);
                                }
                                return;
                            }
                            #absent_extra_offset
                            unsafe { *ast.extra_data.get_unchecked_mut(offset) = #absent_write; }
                        }
                    });
                } else if field_index == inline_field {
                    field_getters.extend(quote! {
                        #[inline]
                        pub fn #inline_getter<'a>(self, ast: &crate::Ast<'a>) -> #inline_ret {
                            if (unsafe { *ast.nodes.flags_unchecked(self.0) } & #spill_bit) == 0 {
                                let raw = unsafe {
                                    ast.nodes.data_unchecked(self.0).#member.extra_data_start.raw()
                                };
                                return #inline_from_raw;
                            }
                            #inline_extra_offset
                            unsafe { #inline_read }
                        }
                    });
                    field_setters.extend(quote! {
                        #[inline]
                        pub fn #inline_setter<'a>(self, ast: &mut crate::Ast<'a>, #inline_param: #inline_ret) {
                            if (unsafe { *ast.nodes.flags_unchecked(self.0) } & #spill_bit) == 0 {
                                let raw = #inline_to_raw;
                                unsafe {
                                    ast.nodes.data_mut_unchecked(self.0).#member.extra_data_start =
                                        ExtraDataId::from_raw(raw);
                                }
                                return;
                            }
                            #inline_extra_offset
                            unsafe { *ast.extra_data.get_unchecked_mut(offset) = #inline_write; }
                        }
                    });
                }
            }
        }
        CompactExtra::InlineShortRange {
            flag_shift,
            absent_field,
            range_field,
        } => {
            let mode_mask = 0b11u8 << flag_shift;
            let clear_mode_mask = !mode_mask;
            let absent_offset = extra_index(absent_field);
            let range_offset = extra_index(range_field);

            let absent = &ast.fields[absent_field];
            let absent_ty = &schema.types[absent.type_id];
            let absent_ret = absent_ty.repr_ident(schema);
            let absent_getter = safe_ident(&absent.name.to_case(Case::Snake));
            let absent_setter = format_ident!("set_{}", absent.name);
            let absent_param = format_ident!("{}", absent.name);
            let absent_read = generate_extra_data_to_field(
                absent_ty,
                quote!(ast.extra_data.get_unchecked(offset)),
                schema,
            );
            let absent_write =
                generate_field_to_extra_data(absent_ty, quote!(#absent_param), schema);

            let range = &ast.fields[range_field];
            let range_ty = &schema.types[range.type_id];
            let range_ret = range_ty.repr_ident(schema);
            let range_getter = safe_ident(&range.name.to_case(Case::Snake));
            let range_setter = format_ident!("set_{}", range.name);
            let range_param = format_ident!("{}", range.name);
            let range_read =
                generate_extra_data_to_field(range_ty, quote!(ast.read_extra_data(offset)), schema);
            let range_write = generate_field_to_extra_data(range_ty, quote!(#range_param), schema);

            let (spill_units_absent, spill_units_range) = if absent_offset == 0 && range_offset == 1
            {
                (
                    quote!([#absent_write, range_units[0], range_units[1]]),
                    quote!([
                        ExtraDataUnit {
                            optional_node_id: u32::MAX
                        },
                        range_units[0],
                        range_units[1],
                    ]),
                )
            } else {
                assert_eq!((range_offset, absent_offset), (0, 2));
                (
                    quote!([range_units[0], range_units[1], #absent_write]),
                    quote!([
                        range_units[0],
                        range_units[1],
                        ExtraDataUnit {
                            optional_node_id: u32::MAX
                        },
                    ]),
                )
            };

            let absent_extra_offset = generate_extra_data_offset(absent_offset, &member, 1);
            let range_extra_offset = generate_extra_data_offset(range_offset, &member, 2);

            for (field_index, _) in layout.extra_fields() {
                if field_index == absent_field {
                    field_getters.extend(quote! {
                        #[inline]
                        pub fn #absent_getter<'a>(self, ast: &crate::Ast<'a>) -> #absent_ret {
                            if (unsafe { *ast.nodes.flags_unchecked(self.0) } & #mode_mask) != 0 {
                                return None;
                            }
                            #absent_extra_offset
                            unsafe { #absent_read }
                        }
                    });
                    field_setters.extend(quote! {
                        #[inline]
                        pub fn #absent_setter<'a>(self, ast: &mut crate::Ast<'a>, #absent_param: #absent_ret) {
                            #[cold]
                            #[inline(never)]
                            fn spill<'a>(id: NodeId, ast: &mut crate::Ast<'a>, #absent_param: #absent_ret) {
                                let mode = (unsafe { *ast.nodes.flags_unchecked(id) } >> #flag_shift) & 0b11u8;
                                let start = unsafe { ast.nodes.data_unchecked(id).#member.extra_data_start };
                                let end = ExtraDataId::from_raw(start.raw() + (mode - 1) as u32);
                                let range_units = unsafe {
                                    (ExtraData {
                                        sub_range: SubRange::new(start, end),
                                    })
                                    .units
                                };
                                let extra = ast.add_extra_data_slice(&#spill_units_absent);
                                unsafe {
                                    *ast.nodes.flags_mut_unchecked(id) &= #clear_mode_mask;
                                    ast.nodes.data_mut_unchecked(id).#member.extra_data_start = extra;
                                }
                            }
                            if (unsafe { *ast.nodes.flags_unchecked(self.0) } & #mode_mask) != 0 {
                                if #absent_param.is_some() {
                                    spill(self.0, ast, #absent_param);
                                }
                                return;
                            }
                            #absent_extra_offset
                            unsafe { *ast.extra_data.get_unchecked_mut(offset) = #absent_write; }
                        }
                    });
                } else if field_index == range_field {
                    field_getters.extend(quote! {
                        #[inline]
                        pub fn #range_getter<'a>(self, ast: &crate::Ast<'a>) -> #range_ret {
                            let mode = (unsafe { *ast.nodes.flags_unchecked(self.0) } >> #flag_shift) & 0b11u8;
                            if mode != 0 {
                                let start = unsafe {
                                    ast.nodes.data_unchecked(self.0).#member.extra_data_start
                                };
                                return SubRange::new(
                                    start,
                                    ExtraDataId::from_raw(start.raw() + (mode - 1) as u32),
                                );
                            }
                            #range_extra_offset
                            unsafe { #range_read }
                        }
                    });
                    field_setters.extend(quote! {
                        #[inline]
                        pub fn #range_setter<'a>(self, ast: &mut crate::Ast<'a>, #range_param: #range_ret) {
                            #[cold]
                            #[inline(never)]
                            fn spill<'a>(id: NodeId, ast: &mut crate::Ast<'a>, #range_param: #range_ret) {
                                let range_units = unsafe { (#range_write).units };
                                let extra = ast.add_extra_data_slice(&#spill_units_range);
                                unsafe {
                                    *ast.nodes.flags_mut_unchecked(id) &= #clear_mode_mask;
                                    ast.nodes.data_mut_unchecked(id).#member.extra_data_start = extra;
                                }
                            }
                            if (unsafe { *ast.nodes.flags_unchecked(self.0) } & #mode_mask) != 0 {
                                let len = #range_param.len();
                                if len <= 2 {
                                    unsafe {
                                        let slot = ast.nodes.flags_mut_unchecked(self.0);
                                        *slot = (*slot & #clear_mode_mask) | (((len as u8) + 1u8) << #flag_shift);
                                        ast.nodes.data_mut_unchecked(self.0).#member.extra_data_start =
                                            #range_param.start;
                                    }
                                    return;
                                }
                                spill(self.0, ast, #range_param);
                                return;
                            }
                            #range_extra_offset
                            unsafe { ast.write_extra_data(offset, #range_write); }
                        }
                    });
                }
            }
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
    if let Some(compact) = layout.compact_extra {
        generate_compact_extra_property_accessors(
            ast,
            schema,
            field_getters,
            field_setters,
            layout,
            compact,
        );
        return;
    }
    let member = payload_member(ast);
    for (field_index, offset) in layout.extra_fields() {
        let field = &ast.fields[field_index];
        let field_name = format_ident!("{}", field.name);
        let field_ty = &schema.types[field.type_id].repr_ident(schema);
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
            pub fn #getter_name<'a>(self, ast: &crate::Ast<'a>) -> #field_ty {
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
        let start = unsafe { ast.nodes.data_unchecked(self.0).#member.extra_data_start.index() };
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
            pub fn #setter_name<'a>(self, ast: &mut crate::Ast<'a>, #field_name: #field_ty) {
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
        pub fn #setter_name<'a>(self, ast: &mut crate::Ast<'a>, #field_name: #field_ty) {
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

fn generate_property_for_enum(ast: &AstEnum, schema: &Schema) -> TokenStream {
    let name = format_ident!("{}", ast.name);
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
        let kind_load = has_contextual_variants
            .then(|| quote!(let kind = unsafe { *ast.nodes.kind_unchecked(self.0) };));
        is_variant.extend(quote! {
            #[inline]
            pub fn #is_fn_name(self, ast: &Ast<'_>) -> bool {
                #kind_load
                #kind_check
            }
        });

        let as_fn_name = format_ident!("as_{}", variant.name.to_case(Case::Snake));
        let variant_type = schema.types[variant.type_id.unwrap()].repr_ident(schema);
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
            pub fn #as_fn_name(self, ast: &Ast<'_>) -> Option<#variant_type> {
                let kind = unsafe { *ast.nodes.kind_unchecked(self.0) };
                if #classified_check {
                    Some(#variant_type(self.0))
                } else {
                    None
                }
            }
        });
    }

    quote! {
        impl #name {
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
