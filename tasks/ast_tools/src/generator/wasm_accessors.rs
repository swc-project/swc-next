use std::{fs, io};

use convert_case::{Case, Casing};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use crate::{
    AST_CRATE_PATH,
    output::{RawOutput, RustOutput, output_path, rust_fmt},
    schema::{AstType, Schema},
    util::safe_ident,
};

const PROVIDER_CRATE_PATH: &str = "swc_ecma_ast_provider";

pub fn wasm_accessors(schema: &Schema) -> [RawOutput; 2] {
    let mut provider_nodes = TokenStream::new();
    let mut sdk_nodes = TokenStream::new();
    for ty in &schema.types {
        let AstType::Struct(ast) = ty else {
            continue;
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
    let handles = schema
        .types
        .iter()
        .filter(|ty| matches!(ty, AstType::Struct(_) | AstType::Enum(_)))
        .map(|ty| format_ident!("{}", ty.name()))
        .collect::<Vec<_>>();
    let ranges = schema
        .types
        .iter()
        .filter(|ty| matches!(ty, AstType::SubRange(_)))
        .map(|ty| ty.repr_ident(schema));
    let scalar_enums = quote! {
        wasm_enum!(#(#scalars),*);
    };
    let provider_wires = quote! {
        #(
            impl Wire for #handles {
                type Raw = u32;

                fn encode(self) -> u32 {
                    self.node_id().raw()
                }

                fn decode(raw: u32) -> Self {
                    // SAFETY: The guest supplies a typed handle from this AST.
                    unsafe { Self::from_node_id_unchecked(NodeId::from_raw_unchecked(raw)) }
                }
            }

            impl OptionalWire for #handles {
                const NONE: u32 = u32::MAX;
            }

            impl WireDefault for #handles {
                const DEFAULT: Option<u32> = None;
            }
        )*

        #(
            impl Wire for #ranges {
                type Raw = u64;

                fn encode(self) -> u64 {
                    let (start, end) = storage::sub_range_bounds(self);
                    pack(start.raw(), end.raw())
                }

                fn decode(raw: u64) -> Self {
                    let (start, end) = crate::wire::unpack(raw);
                    // SAFETY: The guest supplies the bounds of a typed range in this AST.
                    unsafe {
                        storage::sub_range_from_bounds(
                            ExtraDataId::from_raw(start),
                            ExtraDataId::from_raw(end),
                        )
                    }
                }
            }

            impl WireDefault for #ranges {
                const DEFAULT: Option<u64> = Some(0);
            }
        )*

        impl Wire for AstUtf8 {
            type Raw = u64;

            fn encode(self) -> u64 {
                storage::utf8_to_raw(self)
            }

            fn decode(raw: u64) -> Self {
                // SAFETY: The guest supplies a valid UTF-8 handle in this AST.
                unsafe { storage::utf8_from_raw(raw) }
            }
        }

        impl OptionalWire for AstUtf8 {
            const NONE: u64 = u64::MAX;
        }

        impl WireDefault for AstUtf8 {
            const DEFAULT: Option<u64> = Some(0);
        }

        impl Wire for AstWtf8 {
            type Raw = u64;

            fn encode(self) -> u64 {
                storage::wtf8_to_raw(self)
            }

            fn decode(raw: u64) -> Self {
                // SAFETY: The guest supplies a valid WTF-8 handle in this AST.
                unsafe { storage::wtf8_from_raw(raw) }
            }
        }

        impl WireDefault for AstWtf8 {
            const DEFAULT: Option<u64> = Some(0);
        }
    };
    let guest_wires = quote! {
        #(
            impl<B> Wire for #handles<B> {
                type Raw = u32;

                fn encode(self) -> u32 {
                    self.node_id().raw()
                }

                fn decode(raw: u32) -> Self {
                    // SAFETY: The provider returns a typed handle from this AST.
                    unsafe { Self::from_node_id_unchecked(NodeId::new(raw)) }
                }
            }

            impl<B> OptionalWire for #handles<B> {
                const NONE: u32 = u32::MAX;
            }

            impl<B> WireDefault for #handles<B> {
                const DEFAULT: Option<u32> = None;
            }
        )*

        impl<T> Wire for SubRange<T> {
            type Raw = u64;

            fn encode(self) -> u64 {
                super::super::wire::pack(self.start.raw(), self.end.raw())
            }

            fn decode(raw: u64) -> Self {
                let (start, end) = unpack(raw);
                SubRange::new(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
            }
        }

        impl<T> WireDefault for SubRange<T> {
            const DEFAULT: Option<u64> = Some(0);
        }

        impl<B> Wire for AstUtf8<B> {
            type Raw = u64;

            fn encode(self) -> u64 {
                self.raw()
            }

            fn decode(raw: u64) -> Self {
                let (start, end) = unpack(raw);
                Self::new(start, end)
            }
        }

        impl<B> OptionalWire for AstUtf8<B> {
            const NONE: u64 = u64::MAX;
        }

        impl<B> WireDefault for AstUtf8<B> {
            const DEFAULT: Option<u64> = Some(0);
        }

        impl<B> Wire for AstWtf8<B> {
            type Raw = u64;

            fn encode(self) -> u64 {
                self.raw()
            }

            fn decode(raw: u64) -> Self {
                let (start, end) = unpack(raw);
                Self::new(start, end)
            }
        }

        impl<B> WireDefault for AstWtf8<B> {
            const DEFAULT: Option<u64> = Some(0);
        }
    };

    [
        RustOutput {
            path: output_path(PROVIDER_CRATE_PATH, "wasm_accessors"),
            tokens: quote! {
                #scalar_enums
                #provider_wires
                #provider_nodes
            },
        }
        .into(),
        RustOutput {
            path: output_path(AST_CRATE_PATH, "wasm_accessors"),
            tokens: quote! {
                use super::*;

                #scalar_enums
                #guest_wires
                #sdk_nodes
            },
        }
        .into(),
    ]
}

/// The guest uses the same wire values as the provider, with AST types from its own crate.
pub fn write_guest_wire() -> io::Result<()> {
    let source = format!("crates/{PROVIDER_CRATE_PATH}/src/wire.rs");
    let body = fs::read_to_string(&source)?.replace("swc_next_ecma_ast::", "crate::");
    let content = format!(
        "// Generated by ast_tools from {source}.\n{}",
        rust_fmt(&body)
    );
    RawOutput {
        path: format!("crates/{AST_CRATE_PATH}/src/wasm_plugin/wire.rs"),
        content: content.into_bytes(),
    }
    .write_to_file()
}
