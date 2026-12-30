use std::collections::HashSet;

use convert_case::{Case, Casing};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use crate::{
    AST_CRATE_PATH,
    output::{RawOutput, RustOutput, output_path},
    schema::{AstEnum, AstStruct, AstType, Schema},
};

pub fn ast_node(schema: &Schema) -> RawOutput {
    let mut enum_data = TokenStream::new();
    let mut node_impls = TokenStream::new();
    let mut data_accessors = TokenStream::new();
    let mut node_kind_variants = TokenStream::new();
    let mut node_kind_variant_names = Vec::new();
    let mut node_kind_enum_checks = TokenStream::new();
    let mut node_kind_data_variants = TokenStream::new();
    let mut layout_checks = TokenStream::new();
    let node_kind_count = schema
        .types
        .iter()
        .filter(|ty| matches!(ty, AstType::Struct(_)))
        .count() as u8;

    for ty in &schema.types {
        match ty {
            AstType::Struct(ast_struct) => {
                node_impls.extend(generate_node_impls_for_struct(ast_struct));

                let name = format_ident!("{}", ast_struct.name);
                node_kind_variants.extend(quote!(#name,));
                node_kind_variant_names.push(name.clone());
                node_kind_data_variants.extend(quote!(
                    #name(#name<B>) = NodeKind::#name as u8,
                ));
            }
            AstType::Enum(ast_enum) => {
                enum_data.extend(generate_enum_data(ast_enum, schema));
                node_impls.extend(generate_node_impls_for_enum(ast_enum, schema));
                data_accessors.extend(generate_data_accessor(ast_enum, schema));
                node_kind_enum_checks.extend(generate_node_kind_enum_check(ast_enum, schema));
                let data_name = format_ident!("{}Data", ast_enum.name);
                if !ast_enum._attrs.ast_attrs.contains("nested") {
                    layout_checks.extend(quote!(
                        assert!(std::mem::size_of::<#data_name>() == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>());
                        assert!(std::mem::align_of::<#data_name>() == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>());
                    ));
                }
            }
            _ => {}
        }
    }

    let node_kind_data_name = format_ident!("NodeKindData");
    let node_kind_data_traits =
        generate_data_enum_trait_impls(&node_kind_data_name, &node_kind_variant_names, true);

    let node_kind = quote! {
        /// The concrete type stored at a node ID.
        #[repr(u8)]
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum NodeKind {
            #node_kind_variants
        }

        impl NodeKind {
            pub const COUNT: u8 = #node_kind_count;

            #node_kind_enum_checks
        }
    };

    RustOutput {
        path: output_path(AST_CRATE_PATH, "ast_node"),
        tokens: quote! {
            #![allow(unused)]
            use crate::{Ast, GetSpan, SetSpan, ast::*, brand::Brand, handle::*};
            use crate::handle::sealed::AstNode as SealedAstNode;

            #node_kind
            #enum_data

            #[repr(C)]
            struct AstEnumDataRepr<B> {
                kind: NodeKind,
                node_id: NodeId<B>,
            }

            /// The typed wrapper for the concrete node stored at a node ID.
            #[repr(C, u8)]
            pub enum NodeKindData<B = Brand<'static>> {
                #node_kind_data_variants
            }

            #node_kind_data_traits

            const _: () = {
                assert!(std::mem::size_of::<NodeKindData>() == std::mem::size_of::<AstEnumDataRepr<Brand<'static>>>());
                assert!(std::mem::align_of::<NodeKindData>() == std::mem::align_of::<AstEnumDataRepr<Brand<'static>>>());
                #layout_checks
            };

            impl<B> NodeKindData<B> {
                #[inline]
                pub fn node_id(self) -> NodeId<B> {
                    // SAFETY: `NodeKindData<B>` uses the same C layout, discriminant, and node ID
                    // payload as `AstEnumDataRepr<B>` for every variant, and `NodeId<B>` is `Copy`.
                    unsafe { (&raw const self).cast::<AstEnumDataRepr<B>>().read().node_id }
                }

                #[inline]
                pub fn kind(self) -> NodeKind {
                    // SAFETY: `NodeKindData<B>` uses the same C layout and `NodeKind` discriminant
                    // as `AstEnumDataRepr<B>` for every variant.
                    unsafe { (&raw const self).cast::<AstEnumDataRepr<B>>().read().kind }
                }

                #[inline]
                pub(crate) unsafe fn from_raw_parts(kind: NodeKind, node_id: NodeId<B>) -> Self {
                    let repr = AstEnumDataRepr { kind, node_id };
                    // SAFETY: `NodeKindData<B>` uses the same C layout, discriminant, and node ID
                    // payload as `AstEnumDataRepr<B>` for every `NodeKind`.
                    unsafe { (&raw const repr).cast::<NodeKindData<B>>().read() }
                }
            }

            impl<B> From<NodeKindData<B>> for NodeId<B> {
                #[inline]
                fn from(node: NodeKindData<B>) -> Self {
                    node.node_id()
                }
            }

            #node_impls

            impl<'a, B> Ast<'a, B> {
                /// Returns the typed wrapper for the concrete node stored at `node_id`.
                #[inline]
                pub fn kind_data(&self, node_id: NodeId<B>) -> NodeKindData<B> {
                    let kind = self.node_kind(node_id);
                    let repr = AstEnumDataRepr { kind, node_id };
                    // SAFETY: `NodeKindData<B>` uses the same C layout, discriminant, and node ID
                    // payload as `AstEnumDataRepr<B>` for every `NodeKind`.
                    unsafe { (&raw const repr).cast::<NodeKindData<B>>().read() }
                }

                #data_accessors
            }
        },
    }
    .into()
}

fn generate_enum_data(ast: &AstEnum, schema: &Schema) -> TokenStream {
    assert!(
        ast._attrs.ast_attrs.contains("repr"),
        "AST enum `{}` must use `#[ast(repr)]`",
        ast.name
    );

    let data_name = format_ident!("{}Data", ast.name);
    let nested = ast._attrs.ast_attrs.contains("nested");
    let repr = if nested {
        format_ident!("u32")
    } else {
        format_ident!("u8")
    };
    let variants = ast.variants.iter().enumerate().map(|(index, variant)| {
        let variant_name = format_ident!("{}", variant.name);
        let type_id = variant
            .type_id
            .expect("AST enum variants must contain one field");
        let payload = schema.types[type_id].branded_repr_ident(schema);
        let discriminant = if nested {
            let discriminant = (index + 1) as u32;
            quote!(#discriminant)
        } else {
            let AstType::Struct(payload) = &schema.types[type_id] else {
                panic!(
                    "flat AST enum `{}.{}` must contain a struct",
                    ast.name, variant.name
                );
            };
            let node_kind = format_ident!("{}", payload.name);
            quote!(NodeKind::#node_kind as u8)
        };
        quote!(#variant_name(#payload) = #discriminant,)
    });

    let variant_names: Vec<_> = ast
        .variants
        .iter()
        .map(|variant| format_ident!("{}", variant.name))
        .collect();
    let trait_impls = generate_data_enum_trait_impls(&data_name, &variant_names, false);

    quote! {
        #[repr(C, #repr)]
        pub enum #data_name<B = Brand<'static>> {
            #(#variants)*
        }

        #trait_impls
    }
}

fn generate_data_enum_trait_impls(
    enum_name: &syn::Ident,
    variant_names: &[syn::Ident],
    has_node_id_method: bool,
) -> TokenStream {
    let variant_name_strs: Vec<_> = variant_names.iter().map(ToString::to_string).collect();
    let eq_body = if has_node_id_method {
        quote! {
            ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
                && self.node_id() == other.node_id()
        }
    } else {
        quote! {
            ::core::mem::discriminant(self) == ::core::mem::discriminant(other)
                && match self {
                    #(Self::#variant_names(v) => v.node_id(),)*
                } == match other {
                    #(Self::#variant_names(v) => v.node_id(),)*
                }
        }
    };
    let hash_payload = if has_node_id_method {
        quote!(self.node_id().hash(state);)
    } else {
        quote! {
            match self {
                #(Self::#variant_names(v) => v.hash(state),)*
            }
        }
    };

    quote! {
        impl<B> ::core::clone::Clone for #enum_name<B> {
            #[inline(always)]
            fn clone(&self) -> Self {
                *self
            }
        }

        impl<B> ::core::marker::Copy for #enum_name<B> {}

        impl<B> ::core::cmp::PartialEq for #enum_name<B> {
            #[inline]
            fn eq(&self, other: &Self) -> bool {
                #eq_body
            }
        }

        impl<B> ::core::cmp::Eq for #enum_name<B> {}

        impl<B> ::core::hash::Hash for #enum_name<B> {
            #[inline]
            fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
                ::core::mem::discriminant(self).hash(state);
                #hash_payload
            }
        }

        impl<B> ::core::fmt::Debug for #enum_name<B> {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                match self {
                    #(Self::#variant_names(v) => f.debug_tuple(#variant_name_strs).field(v).finish(),)*
                }
            }
        }
    }
}

fn generate_node_kind_enum_check(ast: &AstEnum, schema: &Schema) -> TokenStream {
    let fn_name = format_ident!("is_{}", ast.name.to_case(Case::Snake));
    let mut seen = HashSet::new();
    let node_kinds: Vec<_> = ast
        .variants
        .iter()
        .filter_map(|variant| variant.type_id)
        .flat_map(|type_id| concrete_node_kinds(type_id, schema))
        .filter(|node_kind| seen.insert(node_kind.clone()))
        .map(|node_kind| format_ident!("{node_kind}"))
        .collect();

    quote! {
        #[inline]
        pub const fn #fn_name(self) -> bool {
            matches!(self, #(Self::#node_kinds)|*)
        }
    }
}

fn generate_data_accessor(ast: &AstEnum, schema: &Schema) -> TokenStream {
    let has_nested_enum = ast.variants.iter().any(|variant| {
        variant
            .type_id
            .is_some_and(|type_id| matches!(schema.types[type_id], AstType::Enum(_)))
    });
    let marked_nested = ast._attrs.ast_attrs.contains("nested");
    assert_eq!(
        marked_nested, has_nested_enum,
        "AST enum `{}` must use `#[ast(repr, nested)]` exactly when it directly contains another AST enum",
        ast.name
    );

    if has_nested_enum {
        generate_nested_data_accessor(ast, schema)
    } else {
        generate_flat_data_accessor(ast)
    }
}

fn generate_flat_data_accessor(ast: &AstEnum) -> TokenStream {
    let wrapper_ident = format_ident!("{}", ast.name);
    let data_ident = format_ident!("{}Data", ast.name);
    let fn_name = format_ident!("{}_data", ast.name.to_case(Case::Snake));
    let kind_check = format_ident!("is_{}", ast.name.to_case(Case::Snake));

    let kind = node_kind_access(quote!(self), quote!(node.0));
    quote! {
        #[inline]
        pub fn #fn_name(&self, node: #wrapper_ident<B>) -> #data_ident<B> {
            let kind = #kind;
            debug_assert!(kind.#kind_check());
            let repr = AstEnumDataRepr {
                kind,
                node_id: node.0,
            };
            // SAFETY: Flat `#[ast(repr)]` enums align every data variant discriminant with its
            // payload's `NodeKind`. Typed wrappers guarantee `kind` belongs to this enum.
            unsafe { (&raw const repr).cast::<#data_ident<B>>().read() }
        }
    }
}

fn generate_nested_data_accessor(ast: &AstEnum, schema: &Schema) -> TokenStream {
    let wrapper_ident = format_ident!("{}", ast.name);
    let data_ident = format_ident!("{}Data", ast.name);
    let fn_name = format_ident!("{}_data", ast.name.to_case(Case::Snake));
    let mut seen = HashSet::new();
    let mut arms = TokenStream::new();

    for variant in &ast.variants {
        let Some(type_id) = variant.type_id else {
            continue;
        };
        let variant_ident = format_ident!("{}", variant.name);
        let payload_ident = schema.types[type_id].repr_ident(schema);
        let node_kinds = concrete_node_kinds(type_id, schema);
        for node_kind_name in node_kinds {
            if !seen.insert(node_kind_name.clone()) {
                continue;
            }
            let node_kind = format_ident!("{node_kind_name}");
            let arm = match (
                ast.name.as_str(),
                variant.name.as_str(),
                node_kind_name.as_str(),
            ) {
                // `Expr` also contains function and class nodes. Recover their
                // declaration/expression form from the concrete node payload.
                ("ExportDefaultDeclarationKind", "Expr", "Function") => quote! {
                    NodeKind::Function => {
                        let function = Function(node.0);
                        if function.function_type(self) == FunctionType::FunctionDeclaration {
                            #data_ident::Function(function)
                        } else {
                            #data_ident::Expr(#payload_ident(node.0))
                        }
                    },
                },
                ("ExportDefaultDeclarationKind", "Expr", "Class") => quote! {
                    NodeKind::Class => {
                        let class = Class(node.0);
                        if class.class_type(self) == ClassType::ClassDeclaration {
                            #data_ident::Class(class)
                        } else {
                            #data_ident::Expr(#payload_ident(node.0))
                        }
                    },
                },
                _ => quote! {
                    NodeKind::#node_kind => #data_ident::#variant_ident(#payload_ident(node.0)),
                },
            };
            arms.extend(arm);
        }
    }

    let kind = node_kind_access(quote!(self), quote!(node.0));
    quote! {
        #[inline]
        pub fn #fn_name(&self, node: #wrapper_ident<B>) -> #data_ident<B> {
            match #kind {
                #arms
                // SAFETY: Typed wrappers can only be created by typed AST
                // constructors, so their node kind belongs to this enum.
                _ => unsafe { std::hint::unreachable_unchecked() },
            }
        }
    }
}

pub(crate) fn concrete_node_kinds(type_id: crate::schema::TypeId, schema: &Schema) -> Vec<String> {
    match &schema.types[type_id] {
        AstType::Struct(ast) => vec![ast.name.clone()],
        AstType::Enum(ast) => ast
            .variants
            .iter()
            .filter_map(|variant| variant.type_id)
            .flat_map(|type_id| concrete_node_kinds(type_id, schema))
            .collect(),
        _ => unreachable!("AST enum variants must contain AST nodes"),
    }
}

fn generate_node_impls_for_struct(ast: &AstStruct) -> TokenStream {
    let name = format_ident!("{}", ast.name);
    generate_node_impls(&name)
}

fn generate_node_impls_for_enum(ast: &AstEnum, schema: &Schema) -> TokenStream {
    let name = format_ident!("{}", ast.name);
    let node_impls = generate_node_impls(&name);
    let constructors = ast.variants.iter().map(|variant| {
        let variant_name = format_ident!("{}", variant.name);
        let type_id = variant
            .type_id
            .expect("AST enum variants must contain one field");
        let payload = schema.types[type_id].branded_repr_ident(schema);
        quote! {
            #[allow(non_snake_case)]
            #[inline]
            pub fn #variant_name(node: #payload) -> Self {
                Self(node.node_id())
            }
        }
    });

    quote! {
        #node_impls

        impl<B> #name<B> {
            #(#constructors)*
        }
    }
}

fn generate_node_impls(name: &proc_macro2::Ident) -> TokenStream {
    quote! {
        impl<B> #name<B> {
            #[inline]
            pub fn node_id(self) -> NodeId<B> {
                self.0
            }
        }

        impl<B> From<#name<B>> for NodeId<B> {
            #[inline]
            fn from(node: #name<B>) -> Self {
                node.0
            }
        }

        impl<B> SealedAstNode for #name<B> {}

        impl<B> AstNode<B> for #name<B> {
            #[inline]
            unsafe fn from_node_id_unchecked(node_id: NodeId<B>) -> Self {
                Self(node_id)
            }

            #[inline]
            fn node_id(self) -> NodeId<B> {
                self.0
            }
        }

        impl<B> GetSpan<B> for #name<B> {
            #[inline]
            fn span(self, ast: &Ast<'_, B>) -> crate::Span {
                unsafe { ast.span_unchecked(self.0) }
            }
        }

        impl<B> SetSpan<B> for #name<B> {
            #[inline]
            fn set_span(self, ast: &mut Ast<'_, B>, span: crate::Span) {
                unsafe {
                    ast.set_span_unchecked(self.0, span);
                }
            }
        }
    }
}

/// Reads a node kind after the generated dispatch has established the handle's validity.
pub(crate) fn node_kind_access(ast: TokenStream, node: TokenStream) -> TokenStream {
    quote!(unsafe { #ast.node_kind_unchecked(#node) })
}
