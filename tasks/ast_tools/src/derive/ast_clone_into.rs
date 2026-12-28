use std::collections::HashSet;

use convert_case::{Case, Casing};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use crate::{
    AST_CRATE_PATH,
    generator::ast_node::{concrete_node_kinds, node_kind_access},
    output::{RawOutput, RustOutput, output_path},
    schema::{AstEnum, AstStruct, AstType, Schema},
    util::safe_ident,
};

pub fn ast_clone_into(schema: &Schema) -> RawOutput {
    let mut native_nodes = Vec::new();
    let mut wasm_impls = TokenStream::new();
    for ty in schema.types.iter() {
        match ty {
            AstType::Struct(ast_struct) => {
                native_nodes.push(format_ident!("{}", ast_struct.name));
                wasm_impls.extend(generate_clone_into_for_struct(ast_struct, schema));
            }
            AstType::Enum(ast_enum) => {
                native_nodes.push(format_ident!("{}", ast_enum.name));
                wasm_impls.extend(generate_clone_into_for_enum(ast_enum, schema));
            }
            _ => continue,
        };
    }

    let output = quote! {
        #![allow(unused, clippy::manual_map)]

        #[cfg(not(all(target_arch = "wasm32", feature = "wasm_plugin")))]
        mod native_impl {
            use crate::{Ast, CloneInto, ast::*};

            macro_rules! impl_clone_into_nodes {
                ($($name:ident),* $(,)?) => {
                    $(
                        impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for $name<SrcB> {
                            type Cloned = $name<DstB>;

                            #[inline]
                            fn clone_into_ast(
                                &self,
                                src: &Ast<'a, SrcB>,
                                dst: &mut Ast<'b, DstB>,
                            ) -> Self::Cloned {
                                $name(dst.clone_node_from(src, self.0))
                            }
                        }
                    )*
                };
            }

            impl_clone_into_nodes!(#(#native_nodes),*);
        }

        #[cfg(all(target_arch = "wasm32", feature = "wasm_plugin"))]
        mod wasm_impl {
            use crate::{Ast, CloneInto, GetSpan, NodeKind, ast::*, handle::*};

            #wasm_impls
        }
    };

    RustOutput {
        path: output_path(AST_CRATE_PATH, "ast_clone_into"),
        tokens: output,
    }
    .into()
}

fn generate_clone_into_for_struct(ast: &AstStruct, _schema: &Schema) -> TokenStream {
    let name = format_ident!("{}", ast.name);

    let mut fields_clone_into = TokenStream::new();
    let mut fields_params = Vec::new();
    let mut default_flag_copies = TokenStream::new();
    fields_clone_into.extend(quote! { let span = self.span(src).clone_into_ast(src, dst); });
    fields_params.push(quote!(span));
    for field in ast.fields.iter() {
        let field_ident = safe_ident(&field.name.to_case(Case::Snake));
        if field.attrs.builder_default {
            let setter_ident = format_ident!("set_{}", field.name);
            default_flag_copies.extend(quote! {
                if self.#field_ident(src) {
                    cloned.#setter_ident(dst, true);
                }
            });
            continue;
        }
        fields_clone_into.extend(quote! {
            let #field_ident = self.#field_ident(src).clone_into_ast(src, dst);
        });
        fields_params.push(quote!(#field_ident));
    }

    let fn_name = safe_ident(&ast.name.to_case(Case::Snake));
    let body = if default_flag_copies.is_empty() {
        quote! {
            #fields_clone_into
            dst.#fn_name( #(#fields_params),* )
        }
    } else {
        quote! {
            #fields_clone_into
            let cloned = dst.#fn_name( #(#fields_params),* );
            #default_flag_copies
            cloned
        }
    };
    quote! {
        impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for #name<SrcB> {
            type Cloned = #name<DstB>;

            #[inline]
            fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
                #body
            }
        }
    }
}

fn generate_clone_into_for_enum(ast: &AstEnum, schema: &Schema) -> TokenStream {
    let name = format_ident!("{}", ast.name);

    let mut arms = TokenStream::new();
    let mut seen_node_kinds = HashSet::new();
    for variant in ast.variants.iter() {
        let variant_ident = format_ident!("{}", variant.name);
        let variant_type_id = variant.type_id.unwrap();
        let variant_type = schema.types[variant_type_id].repr_ident(schema);
        let mut node_kind_names: Vec<_> = concrete_node_kinds(variant_type_id, schema)
            .into_iter()
            .filter(|node_kind| seen_node_kinds.insert(node_kind.clone()))
            .collect();

        if ast.name == "ExportDefaultDeclarationKind" && variant.name == "Expr" {
            for contextual_kind in ["Function", "Class"] {
                let Some(index) = node_kind_names
                    .iter()
                    .position(|node_kind| node_kind == contextual_kind)
                else {
                    continue;
                };
                node_kind_names.remove(index);

                let node_kind = format_ident!("{contextual_kind}");
                let concrete_type = format_ident!("{contextual_kind}");
                let (type_getter, declaration_type) = if contextual_kind == "Function" {
                    (
                        format_ident!("function_type"),
                        quote!(FunctionType::FunctionDeclaration),
                    )
                } else {
                    (
                        format_ident!("class_type"),
                        quote!(ClassType::ClassDeclaration),
                    )
                };
                arms.extend(quote! {
                    NodeKind::#node_kind => {
                        let concrete = #concrete_type(self.0);
                        if concrete.#type_getter(src) == #declaration_type {
                            #name::#node_kind(concrete.clone_into_ast(src, dst))
                        } else {
                            #name::#variant_ident(#variant_type(self.0).clone_into_ast(src, dst))
                        }
                    }
                });
            }
        }

        if node_kind_names.is_empty() {
            continue;
        }
        let node_kinds: Vec<_> = node_kind_names
            .iter()
            .map(|node_kind| format_ident!("{node_kind}"))
            .collect();
        arms.extend(quote! {
            #(NodeKind::#node_kinds)|* => {
                #name::#variant_ident(#variant_type(self.0).clone_into_ast(src, dst))
            }
        });
    }

    let node_kind = node_kind_access(quote!(src), quote!(self.0));
    quote! {
        impl<'a, 'b, SrcB, DstB> CloneInto<'a, 'b, SrcB, DstB> for #name<SrcB> {
            type Cloned = #name<DstB>;

            #[inline]
            fn clone_into_ast(&self, src: &Ast<'a, SrcB>, dst: &mut Ast<'b, DstB>) -> Self::Cloned {
                let kind = #node_kind;
                match kind {
                    #arms
                    _ => unsafe { std::hint::unreachable_unchecked() },
                }
            }
        }
    }
}
