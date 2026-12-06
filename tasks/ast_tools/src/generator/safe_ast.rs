use std::collections::HashSet;

use convert_case::{Case, Casing};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use super::ast_node::concrete_node_kinds;
use super::ast_payload::payload_member;
use crate::{
    AST_CRATE_PATH,
    output::{RawOutput, RustOutput},
    schema::{AstEnum, AstStruct, AstType, FieldLocation, Schema, TypeId},
    util::{
        extra_data_unit_count, generate_extra_data_to_field, generate_field_to_extra_data,
        safe_ident,
    },
};

pub fn safe_ast(schema: &Schema) -> Vec<RawOutput> {
    vec![
        safe_ast_node(schema),
        safe_ast_property(schema),
        safe_ast_builder(schema),
        safe_ast_visitor(schema),
    ]
}

fn needs_brand(ty: &AstType) -> bool {
    match ty {
        AstType::Struct(_) | AstType::Enum(_) | AstType::SubRange(_) => true,
        AstType::Option(_) => false,
        AstType::Primitive(p) => matches!(p.name, "AstUtf8" | "AstWtf8"),
    }
}

fn branded_ty(ty: &AstType, schema: &Schema) -> TokenStream {
    match ty {
        AstType::Struct(_) | AstType::Enum(_) | AstType::SubRange(_) => {
            let raw = ty.repr_ident(schema);
            quote!(Key<'id, #raw>)
        }
        AstType::Option(opt) => {
            let inner = branded_ty(&schema.types[opt.inner_type_id], schema);
            quote!(Option<#inner>)
        }
        AstType::Primitive(p) if matches!(p.name, "AstUtf8" | "AstWtf8") => {
            let raw = format_ident!("{}", p.name);
            quote!(Key<'id, #raw>)
        }
        AstType::Primitive(_) => ty.repr_ident(schema),
    }
}

fn wrap_expr(ty: &AstType, schema: &Schema, expr: TokenStream) -> TokenStream {
    match ty {
        AstType::Struct(_) | AstType::Enum(_) | AstType::SubRange(_) => {
            quote!(Key::new(#expr))
        }
        AstType::Option(opt) => {
            let inner = &schema.types[opt.inner_type_id];
            if needs_brand(inner) {
                quote!((#expr).map(Key::new))
            } else {
                expr
            }
        }
        AstType::Primitive(p) if matches!(p.name, "AstUtf8" | "AstWtf8") => {
            quote!(Key::new(#expr))
        }
        AstType::Primitive(_) => expr,
    }
}

fn unwrap_expr(ty: &AstType, schema: &Schema, expr: TokenStream) -> TokenStream {
    match ty {
        AstType::Struct(_) | AstType::Enum(_) | AstType::SubRange(_) => {
            quote!((#expr).raw)
        }
        AstType::Option(opt) => {
            let inner = &schema.types[opt.inner_type_id];
            if needs_brand(inner) {
                quote!((#expr).map(Key::into_raw))
            } else {
                expr
            }
        }
        AstType::Primitive(p) if matches!(p.name, "AstUtf8" | "AstWtf8") => {
            quote!((#expr).raw)
        }
        AstType::Primitive(_) => expr,
    }
}

fn safe_ast_node(schema: &Schema) -> RawOutput {
    let mut enum_data = TokenStream::new();
    let mut enum_constructors = TokenStream::new();
    let mut data_accessors = TokenStream::new();
    let mut node_kind_data_variants = TokenStream::new();

    for ty in &schema.types {
        match ty {
            AstType::Struct(ast_struct) => {
                let name = format_ident!("{}", ast_struct.name);
                node_kind_data_variants.extend(quote!(
                    #name(Key<'id, #name>) = NodeKind::#name as u8,
                ));
            }
            AstType::Enum(ast_enum) => {
                enum_data.extend(generate_safe_enum_data(ast_enum, schema));
                enum_constructors.extend(generate_safe_enum_constructors(ast_enum, schema));
                data_accessors.extend(generate_safe_data_accessor(ast_enum));
            }
            _ => {}
        }
    }

    RustOutput {
        path: format!("crates/{AST_CRATE_PATH}/src/safe/generated/ast_node.rs"),
        tokens: quote! {
            #![allow(unused)]
            use crate::safe::{Ast, Key};
            use crate::{AstNode, NodeId, NodeKind, ast::*};

            #enum_data

            #[repr(C)]
            struct AstEnumDataRepr<'id> {
                kind: NodeKind,
                node_id: Key<'id, NodeId>,
            }

            /// Branded typed wrapper for the concrete node stored at a node ID.
            #[repr(C, u8)]
            #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
            pub enum NodeKindData<'id> {
                #node_kind_data_variants
            }

            impl<'id> NodeKindData<'id> {
                #[inline(always)]
                pub fn node_id(self) -> Key<'id, NodeId> {
                    // SAFETY: `NodeKindData` uses the same C layout, discriminant, and branded
                    // node ID payload as `AstEnumDataRepr` for every variant.
                    unsafe { std::mem::transmute::<Self, AstEnumDataRepr<'id>>(self).node_id }
                }
            }

            #enum_constructors

            impl<'a, 'id> Ast<'a, 'id> {
                /// Returns the branded typed wrapper for the concrete node stored at `node_id`.
                #[inline(always)]
                pub fn kind_data(&self, node_id: Key<'id, NodeId>) -> NodeKindData<'id> {
                    let kind = self.node_kind(node_id);
                    // SAFETY: `NodeKindData` uses the same C layout, discriminant, and branded
                    // node ID payload as `AstEnumDataRepr` for every `NodeKind`.
                    unsafe { std::mem::transmute(AstEnumDataRepr { kind, node_id }) }
                }

                #data_accessors
            }
        },
    }
    .into()
}

fn generate_safe_enum_data(ast: &AstEnum, schema: &Schema) -> TokenStream {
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
        let payload = schema.types[type_id].repr_ident(schema);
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
        quote!(#variant_name(Key<'id, #payload>) = #discriminant,)
    });

    quote! {
        #[repr(C, #repr)]
        #[derive(Debug, Copy, Clone, PartialEq, Eq, Hash)]
        pub enum #data_name<'id> {
            #(#variants)*
        }
    }
}

fn generate_safe_enum_constructors(ast: &AstEnum, schema: &Schema) -> TokenStream {
    let name = format_ident!("{}", ast.name);
    let constructors = ast.variants.iter().map(|variant| {
        let variant_name = format_ident!("{}", variant.name);
        let type_id = variant
            .type_id
            .expect("AST enum variants must contain one field");
        let payload = schema.types[type_id].repr_ident(schema);
        quote! {
            #[allow(non_snake_case)]
            #[inline(always)]
            pub fn #variant_name(node: Key<'id, #payload>) -> Self {
                Self::new(#name::#variant_name(node.raw))
            }
        }
    });

    quote! {
        impl<'id> Key<'id, #name> {
            #(#constructors)*
        }
    }
}

fn generate_safe_data_accessor(ast: &AstEnum) -> TokenStream {
    let wrapper_ident = format_ident!("{}", ast.name);
    let data_ident = format_ident!("{}Data", ast.name);
    let fn_name = format_ident!("{}_data", ast.name.to_case(Case::Snake));
    let nested = ast._attrs.ast_attrs.contains("nested");

    if !nested {
        let kind_check = format_ident!("is_{}", ast.name.to_case(Case::Snake));
        quote! {
            #[inline(always)]
            pub fn #fn_name(&self, node: Key<'id, #wrapper_ident>) -> #data_ident<'id> {
                let kind = self.node_kind(node.node_id());
                debug_assert!(kind.#kind_check());
                // SAFETY: Flat `#[ast(repr)]` enums align every data variant discriminant with its
                // payload's `NodeKind`, and `Key<'id, _>` guarantees `kind` belongs to this enum.
                unsafe {
                    std::mem::transmute(AstEnumDataRepr {
                        kind,
                        node_id: node.node_id(),
                    })
                }
            }
        }
    } else {
        let arms = ast.variants.iter().map(|variant| {
            let variant_ident = format_ident!("{}", variant.name);
            quote! {
                crate::#data_ident::#variant_ident(v) => #data_ident::#variant_ident(Key::new(v)),
            }
        });
        quote! {
            #[inline(always)]
            pub fn #fn_name(&self, node: Key<'id, #wrapper_ident>) -> #data_ident<'id> {
                match self.inner.#fn_name(node.raw) {
                    #(#arms)*
                }
            }
        }
    }
}

fn safe_ast_property(schema: &Schema) -> RawOutput {
    let mut impls = TokenStream::new();
    for ty in schema.types.iter() {
        match ty {
            AstType::Struct(ast_struct) => {
                impls.extend(generate_safe_property_for_struct(ast_struct, schema));
            }
            AstType::Enum(ast_enum) => {
                impls.extend(generate_safe_property_for_enum(ast_enum, schema));
            }
            _ => continue,
        }
    }

    RustOutput {
        path: format!("crates/{AST_CRATE_PATH}/src/safe/generated/ast_property.rs"),
        tokens: quote! {
            #![allow(unused, clippy::useless_conversion)]
            use crate::safe::{Ast, Key};
            use crate::*;

            #impls
        },
    }
    .into()
}

fn generate_safe_property_for_struct(ast: &AstStruct, schema: &Schema) -> TokenStream {
    let name = format_ident!("{}", ast.name);
    let mut getters = TokenStream::new();
    let mut setters = TokenStream::new();

    for field in &ast.fields {
        let field_name = format_ident!("{}", field.name);
        let getter_name = safe_ident(&field.name.to_case(Case::Snake));
        let setter_name = format_ident!("set_{}", field_name);
        let field_ty = &schema.types[field.type_id];
        let ret_ty = branded_ty(field_ty, schema);
        let wrapped = wrap_expr(field_ty, schema, quote!(self.raw.#getter_name(&ast.inner)));
        let unwrapped = unwrap_expr(field_ty, schema, quote!(#field_name));

        getters.extend(quote! {
            #[inline(always)]
            pub fn #getter_name(self, ast: &Ast<'_, 'id>) -> #ret_ty {
                #wrapped
            }
        });

        setters.extend(quote! {
            #[inline(always)]
            pub fn #setter_name(self, ast: &mut Ast<'_, 'id>, #field_name: #ret_ty) {
                self.raw.#setter_name(&mut ast.inner, #unwrapped);
            }
        });
    }

    quote! {
        impl<'id> Key<'id, #name> {
            #getters
            #setters
        }
    }
}

fn generate_safe_property_for_enum(ast: &AstEnum, schema: &Schema) -> TokenStream {
    let name = format_ident!("{}", ast.name);
    let mut is_methods = TokenStream::new();
    let mut as_methods = TokenStream::new();

    for variant in &ast.variants {
        let is_fn_name = format_ident!("is_{}", variant.name.to_case(Case::Snake));
        let as_fn_name = format_ident!("as_{}", variant.name.to_case(Case::Snake));
        let variant_ty = schema.types[variant.type_id.unwrap()].repr_ident(schema);

        is_methods.extend(quote! {
            #[inline(always)]
            pub fn #is_fn_name(self, ast: &Ast<'_, 'id>) -> bool {
                self.raw.#is_fn_name(&ast.inner)
            }
        });

        as_methods.extend(quote! {
            #[inline(always)]
            pub fn #as_fn_name(self, ast: &Ast<'_, 'id>) -> Option<Key<'id, #variant_ty>> {
                self.raw.#as_fn_name(&ast.inner).map(Key::new)
            }
        });
    }

    quote! {
        impl<'id> Key<'id, #name> {
            #is_methods
            #as_methods
        }
    }
}

#[derive(Default)]
struct SafeEnumBuilderContext {
    ret_ty: TokenStream,
    name: Vec<String>,
}

fn safe_ast_builder(schema: &Schema) -> RawOutput {
    let mut build_functions = TokenStream::new();

    for ty in schema.types.iter() {
        match ty {
            AstType::Struct(ast_struct) => {
                let fn_name = safe_ident(&ast_struct.name.to_case(Case::Snake));
                let ret_ty = format_ident!("{}", ast_struct.name);
                let (params, args) = generate_safe_builder_params_and_args(ast_struct, schema);
                build_functions.extend(quote! {
                    #[inline(always)]
                    pub fn #fn_name(&mut self, span: Span, #params) -> Key<'id, #ret_ty> {
                        Key::new(self.inner.#fn_name(span, #args))
                    }
                });
            }
            AstType::Enum(ast_enum) => {
                let ret_ty = format_ident!("{}", ast_enum.name);
                let mut ctx = SafeEnumBuilderContext {
                    ret_ty: quote!(Key<'id, #ret_ty>),
                    ..Default::default()
                };
                build_functions.extend(generate_safe_enum_builders(ast_enum, schema, &mut ctx));
            }
            _ => continue,
        }
    }

    RustOutput {
        path: format!("crates/{AST_CRATE_PATH}/src/safe/generated/ast_builder.rs"),
        tokens: quote! {
            #![allow(unused, clippy::too_many_arguments)]
            use crate::safe::{Ast, Key};
            use crate::*;

            impl<'a, 'id> Ast<'a, 'id> {
                #build_functions
            }
        },
    }
    .into()
}

fn generate_safe_enum_builders(
    ast: &AstEnum,
    schema: &Schema,
    ctx: &mut SafeEnumBuilderContext,
) -> TokenStream {
    let mut out = TokenStream::new();
    ctx.name.push(ast.name.clone());

    for variant in &ast.variants {
        let Some(payload_ty_id) = variant.type_id else {
            continue;
        };

        match &schema.types[payload_ty_id] {
            AstType::Struct(ast_struct) => {
                let ret_ty = &ctx.ret_ty;
                let mut fn_name = String::new();
                for name in &ctx.name {
                    fn_name.push_str(name);
                }
                let has_duplicate_payload = ast
                    .variants
                    .iter()
                    .filter(|candidate| candidate.type_id == Some(payload_ty_id))
                    .count()
                    > 1;
                if has_duplicate_payload {
                    fn_name.push_str(&variant.name);
                } else {
                    fn_name.push_str(&ast_struct.name);
                }
                let fn_name = safe_ident(&fn_name.to_case(Case::Snake));
                let (params, args) = generate_safe_builder_params_and_args(ast_struct, schema);
                out.extend(quote! {
                    #[inline(always)]
                    pub fn #fn_name(&mut self, span: Span, #params) -> #ret_ty {
                        Key::new(self.inner.#fn_name(span, #args))
                    }
                });
            }
            AstType::Enum(inner_enum) => {
                out.extend(generate_safe_enum_builders(inner_enum, schema, ctx));
            }
            _ => unreachable!(),
        }
    }

    ctx.name.pop();
    out
}

fn generate_safe_builder_params_and_args(
    ast: &AstStruct,
    schema: &Schema,
) -> (TokenStream, TokenStream) {
    let mut params = Vec::with_capacity(ast.fields.len());
    let mut args = Vec::with_capacity(ast.fields.len());
    for field in &ast.fields {
        let field_name = format_ident!("{}", field.name);
        let field_ty = &schema.types[field.type_id];
        let param_ty = branded_ty(field_ty, schema);
        let arg = unwrap_expr(field_ty, schema, quote!(#field_name));
        params.push(quote!(#field_name: #param_ty));
        args.push(arg);
    }
    (quote!(#(#params),*), quote!(#(#args),*))
}

fn is_ts_type_root(name: &str) -> bool {
    matches!(
        name,
        "TsType"
            | "TsTypeAnnotation"
            | "TsTypeParameterDeclaration"
            | "TsTypeParameterInstantiation"
            | "TsInterfaceDeclaration"
            | "TsTypeAliasDeclaration"
            | "TsClassImplements"
            | "TsIndexSignature"
            | "TsThisParameter"
            | "TsNamespaceExportDeclaration"
            | "TsGlobalDeclaration"
    )
}

fn should_visit_type(type_id: TypeId, schema: &Schema) -> bool {
    match &schema.types[type_id] {
        AstType::Struct(_) | AstType::Enum(_) => true,
        AstType::SubRange(ast) => should_visit_type(ast.inner_type_id, schema),
        AstType::Option(ast) => should_visit_type(ast.inner_type_id, schema),
        AstType::Primitive(_) => false,
    }
}

fn safe_ast_visitor(schema: &Schema) -> RawOutput {
    let visit = generate_safe_visit(schema);
    let traverse = generate_safe_traverse(schema);
    let traverse_mut = generate_safe_traverse_mut(schema);

    RustOutput {
        path: format!("crates/{AST_CRATE_PATH}/src/safe/generated/ast_visitor.rs"),
        tokens: quote! {
            #![allow(unused, clippy::useless_conversion, clippy::single_match)]
            use crate::safe::{
                Ast, Key, NodeKindData, TraverseCtx, TraverseMutCtx, traverse_mut_slot,
            };
            use crate::visit::WalkMut;
            use crate::{AstNode, TraverseAction, ast::*, node_id::*, *};

            #visit
            #traverse
            #traverse_mut
        },
    }
    .into()
}

fn generate_safe_visit(schema: &Schema) -> TokenStream {
    let mut visit_functions = TokenStream::new();
    let mut visit_with_impls = TokenStream::new();
    let mut visit_mut_functions = TokenStream::new();
    let mut visit_mut_with_impls = TokenStream::new();

    visit_functions.extend(quote! {
        /// Whether default visitor methods traverse pure TypeScript type subtrees.
        const VISIT_TS_TYPES: bool = true;

        fn ast(&self) -> &Ast<'a, 'id>;

        #[inline]
        fn enter_node(&mut self, node: NodeKindData<'id>) {}
        #[inline]
        fn leave_node(&mut self, node: NodeKindData<'id>) {}
    });

    visit_mut_functions.extend(quote! {
        /// Whether default visitor methods traverse pure TypeScript type subtrees.
        const VISIT_TS_TYPES: bool = true;

        fn ast(&mut self) -> &mut Ast<'a, 'id>;
    });

    for ty in schema.types.iter() {
        match ty {
            AstType::Struct(ast) => {
                let fn_name = format_ident!("visit_{}", &ast.name.to_case(Case::Snake));
                let fn_mut_name = format_ident!("visit_mut_{}", &ast.name.to_case(Case::Snake));
                let raw_ident = ty.repr_ident(schema);
                let ty_ident = branded_ty(ty, schema);

                let visit_body = quote! {
                    self.enter_node(NodeKindData::#raw_ident(node));
                    <#ty_ident as VisitWith<'a, 'id, Self>>::visit_children_with(node, self);
                    self.leave_node(NodeKindData::#raw_ident(node));
                };
                let visit_mut_body = quote! {
                    <#ty_ident as VisitMutWith<'a, 'id, Self>>::visit_mut_children_with(node, self)
                };
                if is_ts_type_root(&ast.name) {
                    visit_functions.extend(quote! {
                        #[inline]
                        fn #fn_name(&mut self, node: #ty_ident) {
                            if Self::VISIT_TS_TYPES {
                                #visit_body
                            }
                        }
                    });
                    visit_mut_functions.extend(quote! {
                        #[inline]
                        fn #fn_mut_name(&mut self, node: #ty_ident) -> Option<#ty_ident> {
                            if Self::VISIT_TS_TYPES {
                                #visit_mut_body
                            } else {
                                None
                            }
                        }
                    });
                } else {
                    visit_functions.extend(quote! {
                        #[inline]
                        fn #fn_name(&mut self, node: #ty_ident) {
                            #visit_body
                        }
                    });
                    visit_mut_functions.extend(quote! {
                        #[inline]
                        fn #fn_mut_name(&mut self, node: #ty_ident) -> Option<#ty_ident> {
                            #visit_mut_body
                        }
                    });
                }

                let mut field_loads = TokenStream::new();
                let mut visit_children = TokenStream::new();
                let mut visit_mut_children = TokenStream::new();
                let has_visited_extra =
                    ast.fields.iter().enumerate().any(|(field_index, field)| {
                        should_visit_type(field.type_id, schema)
                            && matches!(ast.layout.fields[field_index], FieldLocation::Extra { .. })
                    });
                let member = payload_member(ast);
                if has_visited_extra {
                    visit_mut_children.extend(quote! {
                        let _extra_start = unsafe {
                            swc_next_allocator::Idx::index(
                                visitor
                                    .ast()
                                    .inner
                                    .nodes
                                    .data_unchecked(self.raw.node_id())
                                    .#member
                                    .extra_data_start,
                            )
                        };
                    });
                }
                for (field_index, field) in ast.fields.iter().enumerate() {
                    if !should_visit_type(field.type_id, schema) {
                        continue;
                    }
                    let field_ty = &schema.types[field.type_id];
                    let field_ty_ident = branded_ty(field_ty, schema);
                    let getter_name = safe_ident(&field.name.to_case(Case::Snake));
                    let setter_name = format_ident!("set_{}", format_ident!("{}", field.name));
                    let field_value = format_ident!("field_value_{field_index}");

                    field_loads.extend(quote! {
                        let #field_value = self.#getter_name(visitor.ast());
                    });
                    visit_children.extend(quote! {
                        <#field_ty_ident as VisitWith<'a, 'id, V>>::visit_with(#field_value, visitor);
                    });
                    if let FieldLocation::Extra { index } = ast.layout.fields[field_index] {
                        let unit_count = extra_data_unit_count(field_ty, schema);
                        let data = if unit_count == 2 {
                            quote!(ast.read_extra_data(offset))
                        } else {
                            quote!(ast.extra_data.get_unchecked(offset))
                        };
                        let read_expr = generate_extra_data_to_field(field_ty, data, schema);
                        let wrapped_read =
                            wrap_expr(field_ty, schema, quote!(unsafe { #read_expr }));
                        let write_back = if field.attrs.invalidates.is_empty() {
                            let unwrapped_val = unwrap_expr(field_ty, schema, quote!(field_value));
                            let val_expr =
                                generate_field_to_extra_data(field_ty, unwrapped_val, schema);
                            if unit_count == 2 {
                                quote! {
                                    unsafe {
                                        visitor.ast().inner.write_extra_data_cold(
                                            _extra_start,
                                            #index,
                                            #val_expr,
                                        );
                                    }
                                }
                            } else {
                                quote! {
                                    unsafe {
                                        visitor.ast().inner.write_extra_unit_cold(
                                            _extra_start,
                                            #index,
                                            #val_expr,
                                        );
                                    }
                                }
                            }
                        } else {
                            quote! {
                                self.#setter_name(visitor.ast(), field_value);
                            }
                        };
                        visit_mut_children.extend(quote! {
                            let field_value = {
                                let ast = &visitor.ast().inner;
                                let offset = ExtraDataId::from_usize_unchecked(unsafe {
                                    _extra_start.unchecked_add(#index)
                                });
                                #wrapped_read
                            };
                            if let Some(field_value) =
                                <#field_ty_ident as VisitMutWith<'a, 'id, V>>::visit_mut_with(
                                    field_value,
                                    visitor,
                                )
                            {
                                #write_back
                            }
                        });
                    } else {
                        visit_mut_children.extend(quote! {
                            let field_value = self.#getter_name(visitor.ast());
                            if let Some(field_value) =
                                <#field_ty_ident as VisitMutWith<'a, 'id, V>>::visit_mut_with(
                                    field_value,
                                    visitor,
                                )
                            {
                                self.#setter_name(visitor.ast(), field_value);
                            }
                        });
                    }
                }

                visit_with_impls.extend(quote! {
                    impl<'a, 'id, V: ?Sized + Visit<'a, 'id>> VisitWith<'a, 'id, V> for #ty_ident {
                        #[inline]
                        fn visit_with(self, visitor: &mut V) {
                            <V as Visit<'a, 'id>>::#fn_name(visitor, self)
                        }

                        #[inline]
                        fn visit_children_with(self, visitor: &mut V) {
                            #field_loads
                            #visit_children
                        }
                    }
                });
                visit_mut_with_impls.extend(quote! {
                    impl<'a, 'id, V: ?Sized + VisitMut<'a, 'id>> VisitMutWith<'a, 'id, V>
                        for #ty_ident
                    {
                        #[inline]
                        fn visit_mut_with(self, visitor: &mut V) -> Option<Self> {
                            <V as VisitMut<'a, 'id>>::#fn_mut_name(visitor, self)
                        }

                        #[inline]
                        fn visit_mut_children_with(self, visitor: &mut V) -> Option<Self> {
                            #visit_mut_children
                            None
                        }
                    }
                });
            }
            AstType::Enum(ast) => {
                let fn_name = format_ident!("visit_{}", &ast.name.to_case(Case::Snake));
                let fn_mut_name = format_ident!("visit_mut_{}", &ast.name.to_case(Case::Snake));
                let ty_ident = branded_ty(ty, schema);

                if is_ts_type_root(&ast.name) {
                    visit_functions.extend(quote! {
                        #[inline]
                        fn #fn_name(&mut self, node: #ty_ident) {
                            if Self::VISIT_TS_TYPES {
                                <#ty_ident as VisitWith<'a, 'id, Self>>::visit_children_with(node, self);
                            }
                        }
                    });
                    visit_mut_functions.extend(quote! {
                        #[inline]
                        fn #fn_mut_name(&mut self, node: #ty_ident) -> Option<#ty_ident> {
                            if Self::VISIT_TS_TYPES {
                                <#ty_ident as VisitMutWith<'a, 'id, Self>>::visit_mut_children_with(node, self)
                            } else {
                                None
                            }
                        }
                    });
                } else {
                    visit_functions.extend(quote! {
                        #[inline]
                        fn #fn_name(&mut self, node: #ty_ident) {
                            <#ty_ident as VisitWith<'a, 'id, Self>>::visit_children_with(node, self)
                        }
                    });
                    visit_mut_functions.extend(quote! {
                        #[inline]
                        fn #fn_mut_name(&mut self, node: #ty_ident) -> Option<#ty_ident> {
                            <#ty_ident as VisitMutWith<'a, 'id, Self>>::visit_mut_children_with(node, self)
                        }
                    });
                }

                let mut visit_children_arms = TokenStream::new();
                let mut visit_mut_children_arms = TokenStream::new();
                let mut seen_node_kinds = HashSet::new();

                for variant in ast.variants.iter() {
                    let Some(variant_type_id) = variant.type_id else {
                        continue;
                    };
                    let variant_ty = &schema.types[variant_type_id];
                    let variant_raw_ident = variant_ty.repr_ident(schema);
                    let variant_ty_ident = branded_ty(variant_ty, schema);
                    let variant_name = format_ident!("{}", variant.name);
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
                            let concrete_ty = format_ident!("{contextual_kind}");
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
                            visit_children_arms.extend(quote! {
                                NodeKind::#node_kind => {
                                    let concrete = Key::new(#concrete_ty(self.raw.node_id()));
                                    if concrete.#type_getter(visitor.ast()) == #declaration_type {
                                        <Key<'id, #concrete_ty> as VisitWith<'a, 'id, V>>::visit_with(concrete, visitor)
                                    } else {
                                        let nested = Key::new(#variant_raw_ident(self.raw.node_id()));
                                        <#variant_ty_ident as VisitWith<'a, 'id, V>>::visit_with(nested, visitor)
                                    }
                                }
                            });
                            visit_mut_children_arms.extend(quote! {
                                NodeKind::#node_kind => {
                                    let concrete = Key::new(#concrete_ty(self.raw.node_id()));
                                    if concrete.#type_getter(visitor.ast()) == #declaration_type {
                                        <Key<'id, #concrete_ty> as VisitMutWith<'a, 'id, V>>::visit_mut_with(
                                            concrete,
                                            visitor,
                                        ).map(Self::#node_kind)
                                    } else {
                                        let nested = Key::new(#variant_raw_ident(self.raw.node_id()));
                                        <#variant_ty_ident as VisitMutWith<'a, 'id, V>>::visit_mut_with(
                                            nested,
                                            visitor,
                                        ).map(Self::#variant_name)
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
                    visit_children_arms.extend(quote! {
                        #(NodeKind::#node_kinds)|* => {
                            let it = Key::new(#variant_raw_ident(self.raw.node_id()));
                            <#variant_ty_ident as VisitWith<'a, 'id, V>>::visit_with(it, visitor)
                        }
                    });
                    visit_mut_children_arms.extend(quote! {
                        #(NodeKind::#node_kinds)|* => {
                            let it = Key::new(#variant_raw_ident(self.raw.node_id()));
                            <#variant_ty_ident as VisitMutWith<'a, 'id, V>>::visit_mut_with(
                                it,
                                visitor,
                            ).map(Self::#variant_name)
                        }
                    });
                }

                visit_with_impls.extend(quote! {
                    impl<'a, 'id, V: ?Sized + Visit<'a, 'id>> VisitWith<'a, 'id, V> for #ty_ident {
                        #[inline]
                        fn visit_with(self, visitor: &mut V) {
                            <V as Visit<'a, 'id>>::#fn_name(visitor, self)
                        }

                        #[inline]
                        fn visit_children_with(self, visitor: &mut V) {
                            let kind = visitor.ast().node_kind(self.node_id());
                            match kind {
                                #visit_children_arms
                                _ => unsafe { std::hint::unreachable_unchecked() },
                            }
                        }
                    }
                });
                visit_mut_with_impls.extend(quote! {
                    impl<'a, 'id, V: ?Sized + VisitMut<'a, 'id>> VisitMutWith<'a, 'id, V>
                        for #ty_ident
                    {
                        #[inline]
                        fn visit_mut_with(self, visitor: &mut V) -> Option<Self> {
                            <V as VisitMut<'a, 'id>>::#fn_mut_name(visitor, self)
                        }

                        #[inline]
                        fn visit_mut_children_with(self, visitor: &mut V) -> Option<Self> {
                            let kind = visitor.ast().node_kind(self.node_id());
                            match kind {
                                #visit_mut_children_arms
                                _ => unsafe { std::hint::unreachable_unchecked() },
                            }
                        }
                    }
                });
            }
            AstType::Option(ast) => {
                if !should_visit_type(ast.inner_type_id, schema) {
                    continue;
                }
                let inner_type = &schema.types[ast.inner_type_id];
                let (fn_name, fn_mut_name) = match inner_type {
                    AstType::SubRange(range) => {
                        let inner_type = &schema.types[range.inner_type_id];
                        let fn_name =
                            format_ident!("visit_opt_{}s", &inner_type.name().to_case(Case::Snake));
                        let fn_mut_name = format_ident!(
                            "visit_mut_opt_{}s",
                            &inner_type.name().to_case(Case::Snake)
                        );
                        (fn_name, fn_mut_name)
                    }
                    _ => {
                        let fn_name =
                            format_ident!("visit_opt_{}", &inner_type.name().to_case(Case::Snake));
                        let fn_mut_name = format_ident!(
                            "visit_mut_opt_{}",
                            &inner_type.name().to_case(Case::Snake)
                        );
                        (fn_name, fn_mut_name)
                    }
                };
                let ty_ident = branded_ty(ty, schema);

                visit_functions.extend(quote! {
                    #[inline]
                    fn #fn_name(&mut self, node: #ty_ident) {
                        <#ty_ident as VisitWith<'a, 'id, Self>>::visit_children_with(node, self);
                    }
                });
                visit_mut_functions.extend(quote! {
                    #[inline]
                    fn #fn_mut_name(&mut self, node: #ty_ident) -> Option<#ty_ident> {
                        <#ty_ident as VisitMutWith<'a, 'id, Self>>::visit_mut_children_with(node, self)
                    }
                });
                visit_with_impls.extend(quote! {
                    impl<'a, 'id, V: ?Sized + Visit<'a, 'id>> VisitWith<'a, 'id, V> for #ty_ident {
                        #[inline]
                        fn visit_with(self, visitor: &mut V) {
                            <V as Visit<'a, 'id>>::#fn_name(visitor, self)
                        }

                        #[inline]
                        fn visit_children_with(self, visitor: &mut V) {
                            if let Some(it) = self {
                                it.visit_with(visitor);
                            }
                        }
                    }
                });
                visit_mut_with_impls.extend(quote! {
                    impl<'a, 'id, V: ?Sized + VisitMut<'a, 'id>> VisitMutWith<'a, 'id, V>
                        for #ty_ident
                    {
                        #[inline]
                        fn visit_mut_with(self, visitor: &mut V) -> Option<Self> {
                            <V as VisitMut<'a, 'id>>::#fn_mut_name(visitor, self)
                        }

                        #[inline]
                        fn visit_mut_children_with(self, visitor: &mut V) -> Option<Self> {
                            self.and_then(|it| it.visit_mut_with(visitor).map(Some))
                        }
                    }
                });
            }
            AstType::SubRange(ast) => {
                if !should_visit_type(ast.inner_type_id, schema) {
                    continue;
                }
                let inner_type = &schema.types[ast.inner_type_id];
                let (fn_name, fn_mut_name) = match inner_type {
                    AstType::Option(opt) => {
                        let inner_type = &schema.types[opt.inner_type_id];
                        let fn_name = format_ident!(
                            "visit_opt_vec_{}s",
                            &inner_type.name().to_case(Case::Snake)
                        );
                        let fn_mut_name = format_ident!(
                            "visit_mut_opt_vec_{}s",
                            &inner_type.name().to_case(Case::Snake)
                        );
                        (fn_name, fn_mut_name)
                    }
                    _ => {
                        let fn_name =
                            format_ident!("visit_{}s", &inner_type.name().to_case(Case::Snake));
                        let fn_mut_name =
                            format_ident!("visit_mut_{}s", &inner_type.name().to_case(Case::Snake));
                        (fn_name, fn_mut_name)
                    }
                };
                let ty_ident = branded_ty(ty, schema);

                visit_functions.extend(quote! {
                    #[inline]
                    fn #fn_name(&mut self, node: #ty_ident) {
                        <#ty_ident as VisitWith<'a, 'id, Self>>::visit_children_with(node, self)
                    }
                });
                visit_mut_functions.extend(quote! {
                    #[inline]
                    fn #fn_mut_name(&mut self, node: #ty_ident) -> Option<#ty_ident> {
                        <#ty_ident as VisitMutWith<'a, 'id, Self>>::visit_mut_children_with(node, self)
                    }
                });
                visit_with_impls.extend(quote! {
                    impl<'a, 'id, V: ?Sized + Visit<'a, 'id>> VisitWith<'a, 'id, V> for #ty_ident {
                        #[inline]
                        fn visit_with(self, visitor: &mut V) {
                            <V as Visit<'a, 'id>>::#fn_name(visitor, self)
                        }

                        #[inline]
                        fn visit_children_with(self, visitor: &mut V) {
                            for child_idx in self.iter() {
                                let child = visitor.ast().get_node_in_sub_range(child_idx);
                                child.visit_with(visitor);
                            }
                        }
                    }
                });
                visit_mut_with_impls.extend(quote! {
                    impl<'a, 'id, V: ?Sized + VisitMut<'a, 'id>> VisitMutWith<'a, 'id, V>
                        for #ty_ident
                    {
                        #[inline]
                        fn visit_mut_with(self, visitor: &mut V) -> Option<Self> {
                            <V as VisitMut<'a, 'id>>::#fn_mut_name(visitor, self)
                        }

                        #[inline]
                        fn visit_mut_children_with(self, visitor: &mut V) -> Option<Self> {
                            for child_idx in self.iter() {
                                let child = visitor.ast().get_node_in_sub_range(child_idx);
                                if let Some(replacement) = child.visit_mut_with(visitor) {
                                    self.replace_slot(visitor.ast(), child_idx, replacement);
                                }
                            }
                            None
                        }
                    }
                });
            }
            AstType::Primitive(_) => continue,
        }
    }

    quote! {
        pub trait Visit<'a, 'id> {
            #visit_functions
        }

        pub trait VisitWith<'a, 'id, V: ?Sized + Visit<'a, 'id>> {
            fn visit_with(self, visitor: &mut V);
            fn visit_children_with(self, visitor: &mut V);
        }

        #visit_with_impls

        /// Mutably visits branded AST nodes.
        pub trait VisitMut<'a, 'id> {
            #visit_mut_functions
        }

        /// Dispatches mutable visits and reports an optional replacement for `self`.
        pub trait VisitMutWith<'a, 'id, V: ?Sized + VisitMut<'a, 'id>>: Sized {
            fn visit_mut_with(self, visitor: &mut V) -> Option<Self>;
            fn visit_mut_children_with(self, visitor: &mut V) -> Option<Self>;
        }

        #visit_mut_with_impls
    }
}

fn generate_safe_traverse(schema: &Schema) -> TokenStream {
    let mut hooks = TokenStream::new();
    let mut impls = TokenStream::new();
    let mut walks = TokenStream::new();

    for ty in schema.types.iter() {
        if !matches!(ty, AstType::Struct(_) | AstType::Enum(_)) {
            continue;
        }
        let raw_ident = ty.repr_ident(schema);
        let ty_ident = quote!(Key<'id, #raw_ident>);
        let name = ty.name().to_case(Case::Snake);
        let enter_fn = format_ident!("enter_{name}");
        let exit_fn = format_ident!("exit_{name}");
        let walk_fn = format_ident!("walk_{name}");

        hooks.extend(quote! {
            #[inline]
            fn #enter_fn(&mut self, node: #ty_ident, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}

            #[inline]
            fn #exit_fn(&mut self, node: #ty_ident, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}
        });

        let guard = is_ts_type_root(ty.name()).then(|| {
            quote! {
                if !T::VISIT_TS_TYPES {
                    return;
                }
            }
        });

        match ty {
            AstType::Struct(ast) => {
                let mut children = TokenStream::new();
                for field in &ast.fields {
                    if !should_visit_type(field.type_id, schema) {
                        continue;
                    }
                    let getter = safe_ident(&field.name.to_case(Case::Snake));
                    let traverse = safe_traverse_child(
                        &schema.types[field.type_id],
                        schema,
                        quote!(child),
                        true,
                    );
                    children.extend(quote! {
                        let child = node.#getter(ctx.ast);
                        #traverse
                    });
                }
                walks.extend(quote! {
                    #[inline]
                    fn #walk_fn<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
                        node: #ty_ident,
                        traverser: &mut T,
                        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
                    ) {
                        #guard
                        traverser.#enter_fn(node, ctx);
                        #children
                        traverser.#exit_fn(node, ctx);
                    }
                });
            }
            AstType::Enum(ast) => {
                let mut arms = TokenStream::new();
                let mut seen = HashSet::new();
                for variant in &ast.variants {
                    let Some(type_id) = variant.type_id else {
                        continue;
                    };
                    let variant_ty = &schema.types[type_id];
                    let variant_raw = variant_ty.repr_ident(schema);
                    let traverse = safe_traverse_child(
                        variant_ty,
                        schema,
                        quote!(Key::new(#variant_raw(node.raw.node_id()))),
                        false,
                    );
                    let mut node_kinds = Vec::new();
                    for kind in concrete_node_kinds(type_id, schema) {
                        if !seen.insert(kind.clone()) {
                            continue;
                        }
                        let concrete_ty = format_ident!("{kind}");
                        if ast.name == "ExportDefaultDeclarationKind"
                            && variant.name == "Expr"
                            && matches!(kind.as_str(), "Function" | "Class")
                        {
                            let concrete_walk = format_ident!("walk_{}", kind.to_case(Case::Snake));
                            let (getter, declaration) = if kind == "Function" {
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
                                NodeKind::#concrete_ty => {
                                    let concrete = Key::new(#concrete_ty(node.raw.node_id()));
                                    if concrete.#getter(ctx.ast) == #declaration {
                                        #concrete_walk(concrete, traverser, ctx);
                                    } else {
                                        #traverse
                                    }
                                }
                            });
                        } else {
                            node_kinds.push(concrete_ty);
                        }
                    }
                    if !node_kinds.is_empty() {
                        arms.extend(quote! {
                            #(NodeKind::#node_kinds)|* => { #traverse }
                        });
                    }
                }
                walks.extend(quote! {
                    #[inline]
                    fn #walk_fn<'a, 'id, State, T: ?Sized + Traverse<'a, 'id, State>>(
                        node: #ty_ident,
                        traverser: &mut T,
                        ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
                    ) {
                        #guard
                        let kind = ctx.ast.node_kind(node.node_id());
                        match kind {
                            #arms
                            _ => unsafe { std::hint::unreachable_unchecked() },
                        }
                    }
                });
            }
            _ => unreachable!(),
        }

        let child = safe_traverse_child(ty, schema, quote!(self), true);
        impls.extend(quote! {
            impl<'a, 'id, State> TraverseWith<'a, 'id, State> for #ty_ident {
                #[inline]
                fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
                    self,
                    traverser: &mut T,
                    ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
                ) {
                    #guard
                    #child
                }
            }
        });
    }

    quote! {
        /// Hooks invoked before and after each concrete node, with immutable branded AST access.
        pub trait Traverse<'a, 'id, State = ()> {
            /// Whether traversal enters pure TypeScript type subtrees.
            const VISIT_TS_TYPES: bool = true;

            #[inline]
            fn enter_node(&mut self, node_id: Key<'id, NodeId>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}

            #[inline]
            fn exit_node(&mut self, node_id: Key<'id, NodeId>, ctx: &mut TraverseCtx<'_, 'a, 'id, State>) {}

            #hooks
        }

        /// Walks branded AST nodes and invokes their traversal hooks.
        pub trait TraverseWith<'a, 'id, State = ()> {
            fn traverse_with<T: ?Sized + Traverse<'a, 'id, State>>(
                self,
                traverser: &mut T,
                ctx: &mut TraverseCtx<'_, 'a, 'id, State>,
            );
        }

        #impls
        #walks
    }
}

fn safe_traverse_child(
    ty: &AstType,
    schema: &Schema,
    node: TokenStream,
    node_hooks: bool,
) -> TokenStream {
    match ty {
        AstType::Struct(_) | AstType::Enum(_) => {
            let name = ty.name().to_case(Case::Snake);
            let walk_fn = format_ident!("walk_{name}");
            let walk = quote!(#walk_fn(#node, traverser, ctx););
            let walk = if matches!(ty, AstType::Enum(_)) {
                let enter_fn = format_ident!("enter_{name}");
                let exit_fn = format_ident!("exit_{name}");
                quote! {
                    traverser.#enter_fn(#node, ctx);
                    #walk
                    traverser.#exit_fn(#node, ctx);
                }
            } else {
                walk
            };
            let walk = if node_hooks {
                quote! {
                    let node_id = (#node).node_id();
                    traverser.enter_node(node_id, ctx);
                    #walk
                    traverser.exit_node(node_id, ctx);
                }
            } else {
                walk
            };
            quote! {{ #walk }}
        }
        AstType::Option(ast) => {
            let traverse = safe_traverse_child(
                &schema.types[ast.inner_type_id],
                schema,
                quote!(child),
                node_hooks,
            );
            quote! {
                if let Some(child) = #node {
                    #traverse
                }
            }
        }
        AstType::SubRange(ast) => {
            let traverse = safe_traverse_child(
                &schema.types[ast.inner_type_id],
                schema,
                quote!(child),
                node_hooks,
            );
            quote! {
                for child_idx in #node.iter() {
                    let child = ctx.ast.get_node_in_sub_range(child_idx);
                    #traverse
                }
            }
        }
        AstType::Primitive(_) => TokenStream::new(),
    }
}

fn generate_safe_traverse_mut(schema: &Schema) -> TokenStream {
    let mut hooks = TokenStream::new();
    let mut impls = TokenStream::new();
    let mut walks = TokenStream::new();

    for ty in schema.types.iter() {
        if !matches!(ty, AstType::Struct(_) | AstType::Enum(_)) {
            continue;
        }
        let raw_ident = ty.repr_ident(schema);
        let ty_ident = quote!(Key<'id, #raw_ident>);
        let name = ty.name().to_case(Case::Snake);
        let enter = format_ident!("enter_{name}");
        let exit = format_ident!("exit_{name}");
        let walk = format_ident!("walk_mut_{name}");

        hooks.extend(quote! {
            #[inline]
            fn #enter(
                &mut self,
                node: #ty_ident,
                ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
            ) -> TraverseAction<#ty_ident> {
                TraverseAction::Continue
            }

            #[inline]
            fn #exit(
                &mut self,
                node: #ty_ident,
                ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
            ) -> TraverseAction<#ty_ident> {
                TraverseAction::Continue
            }
        });

        let children = match ty {
            AstType::Struct(node) => {
                let mut fields = TokenStream::new();
                for field in &node.fields {
                    if !should_visit_type(field.type_id, schema) {
                        continue;
                    }
                    let getter = safe_ident(&field.name.to_case(Case::Snake));
                    let setter = format_ident!("set_{}", format_ident!("{}", field.name));
                    fields.extend(quote! {
                        if traverse_mut_slot(
                            node.#getter(ctx.ast),
                            traverser,
                            ctx,
                            |ctx, replacement| node.#setter(ctx.ast, replacement),
                        ) {
                            std::hint::cold_path();
                            break 'children WalkMut::Stopped;
                        }
                    });
                }
                if fields.is_empty() {
                    quote!(WalkMut::Continue)
                } else {
                    quote! {
                        'children: {
                            #fields
                            WalkMut::Continue
                        }
                    }
                }
            }
            AstType::Enum(node) => {
                let dispatch = generate_safe_mut_enum_dispatch(node, schema);
                quote! {
                    match #dispatch {
                        children @ (WalkMut::Continue | WalkMut::Stopped) => children,
                        result => {
                            std::hint::cold_path();
                            return result;
                        }
                    }
                }
            }
            _ => unreachable!(),
        };

        let walk_guard = is_ts_type_root(ty.name()).then(|| {
            quote! {
                if !T::VISIT_TS_TYPES {
                    return WalkMut::Continue;
                }
            }
        });
        let action_guard = is_ts_type_root(ty.name()).then(|| {
            quote! {
                if !T::VISIT_TS_TYPES {
                    return TraverseAction::Continue;
                }
            }
        });

        walks.extend(quote! {
            #[inline]
            fn #walk<'a, 'id, State, T: ?Sized + TraverseMut<'a, 'id, State>>(
                node: #ty_ident,
                traverser: &mut T,
                ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
            ) -> WalkMut {
                #walk_guard
                match traverser.#enter(node, ctx) {
                    TraverseAction::Continue => {}
                    action => {
                        std::hint::cold_path();
                        return WalkMut::enter(action.map(Key::into_raw));
                    }
                }
                let children = #children;
                match traverser.#exit(node, ctx) {
                    TraverseAction::Continue => children,
                    action => {
                        std::hint::cold_path();
                        WalkMut::exit(action.map(Key::into_raw), children)
                    }
                }
            }
        });

        impls.extend(quote! {
            impl<'a, 'id, State> TraverseMutWith<'a, 'id, State> for #ty_ident {
                #[inline]
                fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
                    self,
                    traverser: &mut T,
                    ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
                ) -> TraverseAction<Self> {
                    #action_guard
                    let original = self.node_id();
                    traverser.enter_node(original, ctx);
                    let result = #walk(self, traverser, ctx);
                    traverser.exit_node(original, ctx);
                    match result {
                        WalkMut::Continue => TraverseAction::Continue,
                        result => {
                            std::hint::cold_path();
                            result.into_action(|id| Key::new(#raw_ident(id)))
                        }
                    }
                }
            }
        });
    }

    quote! {
        /// Mutable enter/exit traversal over a safely branded AST with parent-applied replacements.
        pub trait TraverseMut<'a, 'id, State = ()> {
            /// Whether traversal enters pure TypeScript type subtrees.
            const VISIT_TS_TYPES: bool = true;

            #[inline]
            fn enter_node(
                &mut self,
                node: Key<'id, NodeId>,
                ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
            ) {}

            #[inline]
            fn exit_node(
                &mut self,
                node: Key<'id, NodeId>,
                ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
            ) {}

            #hooks
        }

        /// Walks a branded node mutably and returns the disposition to its owning slot.
        pub trait TraverseMutWith<'a, 'id, State = ()>: Sized {
            fn traverse_mut_with<T: ?Sized + TraverseMut<'a, 'id, State>>(
                self,
                traverser: &mut T,
                ctx: &mut TraverseMutCtx<'_, 'a, 'id, State>,
            ) -> TraverseAction<Self>;
        }

        #impls
        #walks
    }
}

fn generate_safe_mut_enum_dispatch(node: &AstEnum, schema: &Schema) -> TokenStream {
    let mut arms = TokenStream::new();
    let mut seen = HashSet::new();

    for variant in &node.variants {
        let Some(type_id) = variant.type_id else {
            continue;
        };
        let ty = &schema.types[type_id];
        let inner = ty.repr_ident(schema);
        let walk = format_ident!("walk_mut_{}", ty.name().to_case(Case::Snake));
        let dispatch = quote!(#walk(Key::new(#inner(node.raw.node_id())), traverser, ctx));
        let mut kinds = Vec::new();
        for kind in concrete_node_kinds(type_id, schema) {
            if !seen.insert(kind.clone()) {
                continue;
            }
            let concrete = format_ident!("{kind}");
            if node.name == "ExportDefaultDeclarationKind"
                && variant.name == "Expr"
                && matches!(kind.as_str(), "Function" | "Class")
            {
                let concrete_walk = format_ident!("walk_mut_{}", kind.to_case(Case::Snake));
                let (getter, declaration) = if kind == "Function" {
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
                    NodeKind::#concrete => {
                        let concrete = Key::new(#concrete(node.raw.node_id()));
                        if concrete.#getter(ctx.ast) == #declaration {
                            #concrete_walk(concrete, traverser, ctx)
                        } else {
                            #dispatch
                        }
                    }
                });
            } else {
                kinds.push(concrete);
            }
        }
        if !kinds.is_empty() {
            arms.extend(quote! { #(NodeKind::#kinds)|* => { #dispatch } });
        }
    }

    quote! {
        match ctx.ast.node_kind(node.node_id()) {
            #arms
            _ => unsafe { std::hint::unreachable_unchecked() },
        }
    }
}
