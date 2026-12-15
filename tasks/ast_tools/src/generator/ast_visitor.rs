use std::collections::HashSet;

use convert_case::{Case, Casing};
use proc_macro2::TokenStream;
use quote::{format_ident, quote};

use crate::{
    AST_CRATE_PATH,
    output::{RawOutput, RustOutput, module_output_path},
    schema::{AstType, FieldLocation, Schema, TypeId},
    util::{
        extra_data_unit_count, generate_extra_data_to_field, generate_field_to_extra_data,
        safe_ident,
    },
};

use super::ast_node::{concrete_node_kinds, node_kind_access};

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum VisitorBackend {
    Native,
    WasmPlugin,
}

pub fn ast_visitor(schema: &Schema) -> RawOutput {
    generate_ast_visitor(
        schema,
        VisitorBackend::Native,
        module_output_path(AST_CRATE_PATH, "native", "ast_visitor"),
    )
}

pub(crate) fn wasm_ast_visitor(schema: &Schema) -> RawOutput {
    generate_ast_visitor(
        schema,
        VisitorBackend::WasmPlugin,
        module_output_path(AST_CRATE_PATH, "wasm_plugin", "ast_visitor"),
    )
}

fn generate_ast_visitor(schema: &Schema, backend: VisitorBackend, path: String) -> RawOutput {
    let node_kind = node_kind_access(quote!(visitor.ast()), quote!(self.0));
    let mut visit_functions = TokenStream::new();
    let mut visit_with_impls = TokenStream::new();
    let mut visit_mut_functions = TokenStream::new();
    let mut visit_mut_with_impls = TokenStream::new();

    visit_functions.extend(quote! {
        /// Whether default visitor methods traverse pure TypeScript type subtrees.
        const VISIT_TS_TYPES: bool = true;

        fn ast(&self) -> &Ast<'a, B>;

        #[inline]
        fn enter_node(&mut self, node: NodeKindData<B>) {}
        #[inline]
        fn leave_node(&mut self, node: NodeKindData<B>) {}
    });

    visit_mut_functions.extend(quote! {
        /// Whether default visitor methods traverse pure TypeScript type subtrees.
        const VISIT_TS_TYPES: bool = true;

        fn ast(&mut self) -> &mut Ast<'a, B>;
    });

    for ty in schema.types.iter() {
        match ty {
            AstType::Struct(ast) => {
                let fn_name = format_ident!("visit_{}", &ast.name.to_case(Case::Snake));
                let fn_mut_name = format_ident!("visit_mut_{}", &ast.name.to_case(Case::Snake));
                let raw_ident = ty.repr_ident(schema);
                let ty_ident = ty.branded_repr_ident(schema);

                // Visit/VisitMut
                let visit_body = quote! {
                    self.enter_node(NodeKindData::#raw_ident(node));
                    <#ty_ident as VisitWith<'a, Self, B>>::visit_children_with(node, self);
                    self.leave_node(NodeKindData::#raw_ident(node));
                };
                let visit_mut_body = quote! {
                    <#ty_ident as VisitMutWith<'a, Self, B>>::visit_mut_children_with(node, self)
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
                // VisitWith/VisitMutWith
                let mut field_loads = TokenStream::new();
                let mut visit_children = TokenStream::new();
                let mut visit_mut_children = TokenStream::new();
                let has_visited_extra =
                    ast.fields.iter().enumerate().any(|(field_index, field)| {
                        should_visit_type(field.type_id, schema)
                            && matches!(ast.layout.fields[field_index], FieldLocation::Extra { .. })
                    });
                if has_visited_extra {
                    visit_mut_children.extend(quote! {
                        let _extra_start = unsafe {
                            swc_next_allocator::Idx::index(
                                visitor.ast().extra_data_start(self.0)
                            )
                        };
                    });
                }

                for (field_index, field) in ast.fields.iter().enumerate() {
                    if !should_visit_type(field.type_id, schema) {
                        continue;
                    }

                    let field_ty = &schema.types[field.type_id];
                    let field_ty_ident = field_ty.branded_repr_ident(schema);
                    let getter_name = safe_ident(&field.name.to_case(Case::Snake));
                    let setter_name = format_ident!("set_{}", field.name.to_case(Case::Snake));
                    let field_value = format_ident!("field_value_{field_index}");
                    field_loads.extend(quote! {
                        let #field_value = self.#getter_name(visitor.ast());
                    });
                    visit_children.extend(quote! {
                        <#field_ty_ident as VisitWith<'a, V, B>>::visit_with(#field_value, visitor);
                    });
                    if let FieldLocation::Extra { index } = ast.layout.fields[field_index] {
                        let (read_expr, write_back) = match backend {
                            VisitorBackend::Native => {
                                let unit_count = extra_data_unit_count(field_ty, schema);
                                let data = if unit_count == 2 {
                                    quote!(ast.read_extra_data(offset))
                                } else {
                                    quote!(ast.read_extra_unit(offset))
                                };
                                let read_expr =
                                    generate_extra_data_to_field(field_ty, data, schema);
                                let write_back = if field.attrs.invalidates.is_empty() {
                                    let val_expr = generate_field_to_extra_data(
                                        field_ty,
                                        quote!(field_value),
                                        schema,
                                    );
                                    if unit_count == 2 {
                                        quote! {
                                            unsafe {
                                                visitor.ast().write_extra_data_cold(_extra_start, #index, #val_expr);
                                            }
                                        }
                                    } else {
                                        quote! {
                                            unsafe {
                                                visitor.ast().write_extra_unit_cold(_extra_start, #index, #val_expr);
                                            }
                                        }
                                    }
                                } else {
                                    quote! {
                                        self.#setter_name(visitor.ast(), field_value);
                                    }
                                };
                                (read_expr, write_back)
                            }
                            VisitorBackend::WasmPlugin => {
                                let read_expr = generate_wasm_extra_read(field_ty, schema);
                                let write_back = if field.attrs.invalidates.is_empty() {
                                    generate_wasm_extra_write(field_ty, index, schema)
                                } else {
                                    quote! {
                                        self.#setter_name(visitor.ast(), field_value);
                                    }
                                };
                                (read_expr, write_back)
                            }
                        };
                        visit_mut_children.extend(quote! {
                            let field_value = {
                                let ast = visitor.ast();
                                let offset = ExtraDataId::from_usize_unchecked(unsafe {
                                    _extra_start.unchecked_add(#index)
                                });
                                unsafe { #read_expr }
                            };
                            if let Some(field_value) = <#field_ty_ident as VisitMutWith<'a, V, B>>::visit_mut_with(
                                field_value,
                                visitor,
                            ) {
                                #write_back
                            }
                        });
                    } else {
                        visit_mut_children.extend(quote! {
                            let field_value = self.#getter_name(visitor.ast());
                            if let Some(field_value) = <#field_ty_ident as VisitMutWith<'a, V, B>>::visit_mut_with(
                                field_value,
                                visitor,
                            ) {
                                self.#setter_name(visitor.ast(), field_value);
                            }
                        });
                    }
                }

                visit_with_impls.extend(quote! {
                    impl<'a, B, V: ?Sized + Visit<'a, B>> VisitWith<'a, V, B> for #ty_ident {
                        #[inline]
                        fn visit_with(self, visitor: &mut V) {
                            <V as Visit<'a, B>>::#fn_name(visitor, self)
                        }

                        #[inline]
                        fn visit_children_with(self, visitor: &mut V) {
                            #field_loads
                            #visit_children
                        }
                    }
                });
                visit_mut_with_impls.extend(quote! {
                    impl<'a, B, V: ?Sized + VisitMut<'a, B>> VisitMutWith<'a, V, B> for #ty_ident {
                        #[inline]
                        fn visit_mut_with(self, visitor: &mut V) -> Option<Self> {
                            <V as VisitMut<'a, B>>::#fn_mut_name(visitor, self)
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
                let raw_ident = ty.repr_ident(schema);
                let ty_ident = ty.branded_repr_ident(schema);

                // Visit/VisitMut
                if is_ts_type_root(&ast.name) {
                    visit_functions.extend(quote! {
                        #[inline]
                        fn #fn_name(&mut self, node: #ty_ident) {
                            if Self::VISIT_TS_TYPES {
                                <#ty_ident as VisitWith<'a, Self, B>>::visit_children_with(node, self);
                            }
                        }
                    });
                    visit_mut_functions.extend(quote! {
                        #[inline]
                        fn #fn_mut_name(&mut self, node: #ty_ident) -> Option<#ty_ident> {
                            if Self::VISIT_TS_TYPES {
                                <#ty_ident as VisitMutWith<'a, Self, B>>::visit_mut_children_with(node, self)
                            } else {
                                None
                            }
                        }
                    });
                } else {
                    visit_functions.extend(quote! {
                        #[inline]
                        fn #fn_name(&mut self, node: #ty_ident) {
                            <#ty_ident as VisitWith<'a, Self, B>>::visit_children_with(node, self)
                        }
                    });
                    visit_mut_functions.extend(quote! {
                        #[inline]
                        fn #fn_mut_name(&mut self, node: #ty_ident) -> Option<#ty_ident> {
                            <#ty_ident as VisitMutWith<'a, Self, B>>::visit_mut_children_with(node, self)
                        }
                    });
                }
                // VisitWith/VisitMutWith
                let mut visit_children_arms = TokenStream::new();
                let mut visit_mut_children_arms = TokenStream::new();
                let mut seen_node_kinds = HashSet::new();

                for variant in ast.variants.iter() {
                    let Some(variant_type_id) = variant.type_id else {
                        continue;
                    };

                    let variant_ty = &schema.types[variant_type_id];
                    let variant_raw_ident = variant_ty.repr_ident(schema);
                    let variant_ty_ident = variant_ty.branded_repr_ident(schema);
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
                                    let concrete = #concrete_ty(self.0);
                                    if concrete.#type_getter(visitor.ast()) == #declaration_type {
                                        <#concrete_ty<B> as VisitWith<'a, V, B>>::visit_with(concrete, visitor)
                                    } else {
                                        let nested = #variant_raw_ident(self.0);
                                        <#variant_ty_ident as VisitWith<'a, V, B>>::visit_with(nested, visitor)
                                    }
                                }
                            });
                            visit_mut_children_arms.extend(quote! {
                                NodeKind::#node_kind => {
                                    let concrete = #concrete_ty(self.0);
                                    if concrete.#type_getter(visitor.ast()) == #declaration_type {
                                        <#concrete_ty<B> as VisitMutWith<'a, V, B>>::visit_mut_with(
                                            concrete,
                                            visitor,
                                        ).map(#raw_ident::#node_kind)
                                    } else {
                                        let nested = #variant_raw_ident(self.0);
                                        <#variant_ty_ident as VisitMutWith<'a, V, B>>::visit_mut_with(
                                            nested,
                                            visitor,
                                        ).map(#raw_ident::#variant_name)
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
                            let it = #variant_raw_ident(self.0);
                            <#variant_ty_ident as VisitWith<'a, V, B>>::visit_with(it, visitor)
                        }
                    });
                    visit_mut_children_arms.extend(quote! {
                        #(NodeKind::#node_kinds)|* => {
                            let it = #variant_raw_ident(self.0);
                            <#variant_ty_ident as VisitMutWith<'a, V, B>>::visit_mut_with(
                                it,
                                visitor,
                            ).map(#raw_ident::#variant_name)
                        }
                    });
                }

                visit_with_impls.extend(quote! {
                    impl<'a, B, V: ?Sized + Visit<'a, B>> VisitWith<'a, V, B> for #ty_ident {
                        #[inline]
                        fn visit_with(self, visitor: &mut V) {
                            <V as Visit<'a, B>>::#fn_name(visitor, self)
                        }

                        #[inline]
                        fn visit_children_with(self, visitor: &mut V) {
                            let kind = #node_kind;
                            match kind {
                                #visit_children_arms
                                _ => unsafe { std::hint::unreachable_unchecked() },
                            }
                        }
                    }
                });
                visit_mut_with_impls.extend(quote! {
                    impl<'a, B, V: ?Sized + VisitMut<'a, B>> VisitMutWith<'a, V, B> for #ty_ident {
                        #[inline]
                        fn visit_mut_with(self, visitor: &mut V) -> Option<Self> {
                            <V as VisitMut<'a, B>>::#fn_mut_name(visitor, self)
                        }

                        #[inline]
                        fn visit_mut_children_with(self, visitor: &mut V) -> Option<Self> {
                            let kind = #node_kind;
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

                let ty_ident = ty.branded_repr_ident(schema);

                // Visit/VisitMut
                visit_functions.extend(quote! {
                    #[inline]
                    fn #fn_name(&mut self, node: #ty_ident) {
                        <#ty_ident as VisitWith<'a, Self, B>>::visit_children_with(node, self);
                    }
                });
                visit_mut_functions.extend(quote! {
                    #[inline]
                    fn #fn_mut_name(&mut self, node: #ty_ident) -> Option<#ty_ident> {
                        <#ty_ident as VisitMutWith<'a, Self, B>>::visit_mut_children_with(node, self)
                    }
                });

                // VisitWith/VisitMutWith
                visit_with_impls.extend(quote! {
                    impl<'a, B, V: ?Sized + Visit<'a, B>> VisitWith<'a, V, B> for #ty_ident {
                        #[inline]
                        fn visit_with(self, visitor: &mut V) {
                            <V as Visit<'a, B>>::#fn_name(visitor, self)
                        }

                        #[inline]
                        fn visit_children_with(self, visitor: &mut V) {
                            match self {
                                Some(it) => it.visit_with(visitor),
                                None => {}
                            }
                        }
                    }
                });
                visit_mut_with_impls.extend(quote! {
                    impl<'a, B, V: ?Sized + VisitMut<'a, B>> VisitMutWith<'a, V, B> for #ty_ident {
                        #[inline]
                        fn visit_mut_with(self, visitor: &mut V) -> Option<Self> {
                            <V as VisitMut<'a, B>>::#fn_mut_name(visitor, self)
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
                let ty_ident = ty.branded_repr_ident(schema);

                // Visit/VisitMut
                visit_functions.extend(quote! {
                    #[inline]
                    fn #fn_name(&mut self, node: #ty_ident) {
                        <#ty_ident as VisitWith<'a, Self, B>>::visit_children_with(node, self)
                    }
                });
                visit_mut_functions.extend(quote! {
                    #[inline]
                    fn #fn_mut_name(&mut self, node: #ty_ident) -> Option<#ty_ident> {
                        <#ty_ident as VisitMutWith<'a, Self, B>>::visit_mut_children_with(node, self)
                    }
                });

                // VisitWith/VisitMutWith
                let get_node =
                    quote! ( let child = visitor.ast().get_node_in_sub_range(child_idx); );
                visit_with_impls.extend(quote! {
                    impl<'a, B, V: ?Sized + Visit<'a, B>> VisitWith<'a, V, B> for #ty_ident {
                        #[inline]
                        fn visit_with(self, visitor: &mut V) {
                            <V as Visit<'a, B>>::#fn_name(visitor, self)
                        }

                        #[inline]
                        fn visit_children_with(self, visitor: &mut V) {
                            for child_idx in self.iter() {
                                #get_node
                                child.visit_with(visitor);
                            }
                        }
                    }
                });
                visit_mut_with_impls.extend(quote! {
                    impl<'a, B, V: ?Sized + VisitMut<'a, B>> VisitMutWith<'a, V, B> for #ty_ident {
                        #[inline]
                        fn visit_mut_with(self, visitor: &mut V) -> Option<Self> {
                            <V as VisitMut<'a, B>>::#fn_mut_name(visitor, self)
                        }

                        #[inline]
                        fn visit_mut_children_with(self, visitor: &mut V) -> Option<Self> {
                            for child_idx in self.iter() {
                                #get_node
                                if let Some(replacement) = child.visit_mut_with(visitor) {
                                    self.replace_slot(visitor.ast(), child_idx, replacement);
                                }
                            }
                            None
                        }
                    }
                });
            }
            _ => continue,
        };
    }

    let traverse = generate_traverse(schema);
    let traverse_mut = generate_traverse_mut(schema);

    let extra_imports = match backend {
        VisitorBackend::Native => quote! {
            use crate::native::{ExtraData, ExtraDataUnit};
            use swc_next_allocator::Idx;
        },
        VisitorBackend::WasmPlugin => quote! {
            use swc_next_allocator::Idx;
        },
    };

    let visitors = quote! {
            #![allow(unused, clippy::useless_conversion, clippy::single_match)]
            use crate::*;
            use crate::brand::Brand;
            #extra_imports
            use crate::visit::{TraverseCtx, TraverseMutCtx, WalkMut, traverse_mut_slot};

            pub trait Visit<'a, B = Brand<'static>> {
                #visit_functions
            }

            pub trait VisitWith<'a, V: ?Sized + Visit<'a, B>, B = Brand<'static>> {
                fn visit_with(self, visitor: &mut V);
                fn visit_children_with(self, visitor: &mut V);
            }

            #visit_with_impls

            /// Mutably visits AST nodes.
            ///
            /// A visit method returns `Some(node)` to replace the node in its parent, or `None`
            /// to keep the existing node. Child replacements are applied directly to their
            /// containing node while walking it.
            pub trait VisitMut<'a, B = Brand<'static>> {
                #visit_mut_functions
            }

            /// Dispatches mutable visits and reports an optional replacement for `self`.
            pub trait VisitMutWith<'a, V: ?Sized + VisitMut<'a, B>, B = Brand<'static>>: Sized {
                fn visit_mut_with(self, visitor: &mut V) -> Option<Self>;
                fn visit_mut_children_with(self, visitor: &mut V) -> Option<Self>;
            }

            #visit_mut_with_impls

            #traverse
            #traverse_mut
    };

    RustOutput {
        path,
        tokens: visitors,
    }
    .into()
}

fn generate_traverse(schema: &Schema) -> TokenStream {
    let node_kind = node_kind_access(quote!(ctx.ast), quote!(node.0));
    let trait_name = format_ident!("Traverse");
    let with_trait = format_ident!("TraverseWith");
    let with_fn = format_ident!("traverse_with");
    let ctx_ty = format_ident!("TraverseCtx");
    let walk_prefix = "walk";
    let docs = "Hooks invoked before and after each concrete node, with immutable AST access.";
    let mut hooks = TokenStream::new();
    let mut impls = TokenStream::new();
    let mut walks = TokenStream::new();

    for ty in schema.types.iter() {
        let ty_ident = ty.branded_repr_ident(schema);
        if matches!(ty, AstType::Struct(_) | AstType::Enum(_)) {
            let name = ty.name().to_case(Case::Snake);
            let enter_fn = format_ident!("enter_{name}");
            let exit_fn = format_ident!("exit_{name}");
            hooks.extend(quote! {
                #[inline]
                fn #enter_fn(&mut self, node: #ty_ident, ctx: &mut #ctx_ty<'_, 'a, State, B>) {}

                #[inline]
                fn #exit_fn(&mut self, node: #ty_ident, ctx: &mut #ctx_ty<'_, 'a, State, B>) {}
            });
        }
        let body = match ty {
            AstType::Struct(ast) => {
                let name = ast.name.to_case(Case::Snake);
                let enter_fn = format_ident!("enter_{name}");
                let exit_fn = format_ident!("exit_{name}");
                let walk_fn = format_ident!("{walk_prefix}_{name}");
                let mut children = TokenStream::new();
                for field in &ast.fields {
                    if !should_visit_type(field.type_id, schema) {
                        continue;
                    }
                    let getter = safe_ident(&field.name.to_case(Case::Snake));
                    let traverse = traverse_child(
                        &schema.types[field.type_id],
                        schema,
                        walk_prefix,
                        quote!(child),
                        true,
                    );
                    children.extend(quote! {
                        let child = node.#getter(ctx.ast);
                        #traverse
                    });
                }

                let guard = is_ts_type_root(&ast.name).then(|| {
                    quote! {
                        if !T::VISIT_TS_TYPES {
                            return;
                        }
                    }
                });
                walks.extend(quote! {
                    #[inline]
                    fn #walk_fn<'a, State, B, T: ?Sized + #trait_name<'a, State, B>>(
                        node: #ty_ident,
                        traverser: &mut T,
                        ctx: &mut #ctx_ty<'_, 'a, State, B>,
                    ) {
                        #guard
                        traverser.#enter_fn(node, ctx);
                        #children
                        traverser.#exit_fn(node, ctx);
                    }
                });
                let child = traverse_child(ty, schema, walk_prefix, quote!(self), true);
                quote! {
                    #guard
                    #child
                }
            }
            AstType::Enum(ast) => {
                let walk_fn = format_ident!("{walk_prefix}_{}", ast.name.to_case(Case::Snake));
                let mut arms = TokenStream::new();
                let mut seen = HashSet::new();
                for variant in &ast.variants {
                    let Some(type_id) = variant.type_id else {
                        continue;
                    };
                    let variant_ty = &schema.types[type_id];
                    let variant_ident = variant_ty.repr_ident(schema);
                    let traverse = traverse_child(
                        variant_ty,
                        schema,
                        walk_prefix,
                        quote!(#variant_ident(node.0)),
                        false,
                    );
                    let mut node_kinds = Vec::new();
                    for kind in concrete_node_kinds(type_id, schema) {
                        if !seen.insert(kind.clone()) {
                            continue;
                        }
                        let concrete_ty = format_ident!("{kind}");
                        // These variants share a node kind with Expr but are declarations
                        // only when their contextual type says so, just as in VisitWith.
                        if ast.name == "ExportDefaultDeclarationKind"
                            && variant.name == "Expr"
                            && matches!(kind.as_str(), "Function" | "Class")
                        {
                            let concrete_walk =
                                format_ident!("{walk_prefix}_{}", kind.to_case(Case::Snake));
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
                                    let concrete = #concrete_ty(node.0);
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
                let guard = is_ts_type_root(&ast.name).then(|| {
                    quote! {
                        if !T::VISIT_TS_TYPES {
                            return;
                        }
                    }
                });
                walks.extend(quote! {
                    #[inline]
                    fn #walk_fn<'a, State, B, T: ?Sized + #trait_name<'a, State, B>>(
                        node: #ty_ident,
                        traverser: &mut T,
                        ctx: &mut #ctx_ty<'_, 'a, State, B>,
                    ) {
                        #guard
                        let kind = #node_kind;
                        match kind {
                            #arms
                            _ => unsafe { std::hint::unreachable_unchecked() },
                        }
                    }
                });
                let child = traverse_child(ty, schema, walk_prefix, quote!(self), true);
                quote! {
                    #guard
                    #child
                }
            }
            AstType::Option(ast) => {
                if !should_visit_type(ast.inner_type_id, schema) {
                    continue;
                }
                quote! {
                    if let Some(child) = self {
                        child.traverse_with(traverser, ctx);
                    }
                }
            }
            AstType::SubRange(ast) => {
                if !should_visit_type(ast.inner_type_id, schema) {
                    continue;
                }
                quote! {
                    for child_idx in self.iter() {
                        let child = ctx.ast.get_node_in_sub_range(child_idx);
                        child.traverse_with(traverser, ctx);
                    }
                }
            }
            AstType::Primitive(_) => continue,
        };
        impls.extend(quote! {
            impl<'a, State, B> #with_trait<'a, State, B> for #ty_ident {
                #[inline]
                fn #with_fn<T: ?Sized + #trait_name<'a, State, B>>(
                    self,
                    traverser: &mut T,
                    ctx: &mut #ctx_ty<'_, 'a, State, B>,
                ) {
                    #body
                }
            }
        });
    }

    quote! {
        #[doc = #docs]
        /// Children are always traversed between the enter and exit hooks.
        /// Enum hooks follow the field and variant types along the traversal path.
        /// Each node's enter/exit hooks enclose its enum and concrete hooks, even
        /// when nested enums describe the same node. Direct traversal uses the
        /// same ordering for the root node.
        pub trait #trait_name<'a, State = (), B = Brand<'static>> {
            /// Whether traversal enters pure TypeScript type subtrees.
            const VISIT_TS_TYPES: bool = true;

            #[inline]
            fn enter_node(&mut self, node_id: NodeId<B>, ctx: &mut #ctx_ty<'_, 'a, State, B>) {}

            #[inline]
            fn exit_node(&mut self, node_id: NodeId<B>, ctx: &mut #ctx_ty<'_, 'a, State, B>) {}

            #hooks
        }

        /// Walks AST nodes and invokes their traversal hooks.
        pub trait #with_trait<'a, State = (), B = Brand<'static>> {
            fn #with_fn<T: ?Sized + #trait_name<'a, State, B>>(
                self,
                traverser: &mut T,
                ctx: &mut #ctx_ty<'_, 'a, State, B>,
            );
        }

        #impls
        #walks
    }
}

/// Generate the caller's traversal boundary. Enum dispatch passes `false` since
/// its variants describe the same node; fields and public entry points pass `true`.
fn traverse_child(
    ty: &AstType,
    schema: &Schema,
    walk_prefix: &str,
    node: TokenStream,
    node_hooks: bool,
) -> TokenStream {
    match ty {
        AstType::Struct(_) | AstType::Enum(_) => {
            let name = ty.name().to_case(Case::Snake);
            let walk_fn = format_ident!("{walk_prefix}_{name}");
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
            quote! {{
                #walk
            }}
        }
        AstType::Option(ast) => {
            let traverse = traverse_child(
                &schema.types[ast.inner_type_id],
                schema,
                walk_prefix,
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
            let traverse = traverse_child(
                &schema.types[ast.inner_type_id],
                schema,
                walk_prefix,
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

fn generate_traverse_mut(schema: &Schema) -> TokenStream {
    let mut hooks = TokenStream::new();
    let mut impls = TokenStream::new();
    let mut walks = TokenStream::new();
    for (type_id, ty) in schema.types.iter_enumerated() {
        if !should_visit_type(type_id, schema) {
            continue;
        }
        let ty_ident = ty.branded_repr_ident(schema);
        let raw_ty_ident = ty.repr_ident(schema);
        let body = match ty {
            AstType::Struct(_) | AstType::Enum(_) => {
                let name = ty.name().to_case(Case::Snake);
                let enter = format_ident!("enter_{name}");
                let exit = format_ident!("exit_{name}");
                let walk = format_ident!("walk_mut_{name}");
                hooks.extend(quote! {
                    #[inline]
                    fn #enter(&mut self, node: #ty_ident, ctx: &mut TraverseMutCtx<'_, 'a, State, B>) -> TraverseAction<#ty_ident> {
                        TraverseAction::Continue
                    }
                    #[inline]
                    fn #exit(&mut self, node: #ty_ident, ctx: &mut TraverseMutCtx<'_, 'a, State, B>) -> TraverseAction<#ty_ident> {
                        TraverseAction::Continue
                    }
                });
                // Children evaluate to `Continue` or `Stopped`, so an exit hook
                // that continues passes that result through unchanged.
                let children = match ty {
                    AstType::Struct(node) => {
                        let mut fields = TokenStream::new();
                        for field in &node.fields {
                            if !should_visit_type(field.type_id, schema) {
                                continue;
                            }
                            let getter = safe_ident(&field.name.to_case(Case::Snake));
                            let setter = format_ident!("set_{}", field.name.to_case(Case::Snake));
                            fields.extend(quote! {
                                if traverse_mut_slot(
                                    node.#getter(ctx.ast), traverser, ctx,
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
                        let dispatch = generate_mut_enum_dispatch(node, schema);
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
                    fn #walk<'a, State, B, T: ?Sized + TraverseMut<'a, State, B>>(
                        node: #ty_ident, traverser: &mut T, ctx: &mut TraverseMutCtx<'_, 'a, State, B>,
                    ) -> WalkMut<B> {
                        #walk_guard
                        match traverser.#enter(node, ctx) {
                            TraverseAction::Continue => {},
                            action => {
                                std::hint::cold_path();
                                return WalkMut::enter(action);
                            }
                        }
                        let children = #children;
                        match traverser.#exit(node, ctx) {
                            TraverseAction::Continue => children,
                            action => {
                                std::hint::cold_path();
                                WalkMut::exit(action, children)
                            }
                        }
                    }
                });
                quote! {
                    #action_guard
                    let original = self.node_id();
                    traverser.enter_node(original, ctx);
                    let result = #walk(self, traverser, ctx);
                    traverser.exit_node(original, ctx);
                    match result {
                        WalkMut::Continue => TraverseAction::Continue,
                        result => {
                            std::hint::cold_path();
                            result.into_action(#raw_ty_ident)
                        }
                    }
                }
            }
            AstType::Option(_) => quote! {
                match self {
                    Some(node) => node.traverse_mut_with(traverser, ctx).map(Some),
                    None => TraverseAction::Continue,
                }
            },
            AstType::SubRange(_) => quote! {
                for slot in self.iter() {
                    if traverse_mut_slot(
                        ctx.ast.get_node_in_sub_range(slot), traverser, ctx,
                        |ctx, replacement| self.replace_slot(ctx.ast, slot, replacement),
                    ) {
                        std::hint::cold_path();
                        return TraverseAction::Stop;
                    }
                }
                TraverseAction::Continue
            },
            AstType::Primitive(_) => unreachable!(),
        };
        impls.extend(quote! {
            impl<'a, State, B> TraverseMutWith<'a, State, B> for #ty_ident {
                #[inline]
                fn traverse_mut_with<T: ?Sized + TraverseMut<'a, State, B>>(
                    self, traverser: &mut T, ctx: &mut TraverseMutCtx<'_, 'a, State, B>,
                ) -> TraverseAction<Self> { #body }
            }
        });
    }
    quote! {
        /// Mutable enter/exit traversal with typed, parent-applied replacements.
        ///
        /// Enter and exit hooks return TraverseAction. Skip ends the current
        /// node's remaining typed callbacks; in enter it also skips children.
        /// Stop also stops remaining children and siblings. Replacements end
        /// the old node's typed callbacks. The parent attaches the replacement
        /// before restarting its enter hooks for ReplaceContinue; ReplaceSkip
        /// attaches without visiting it, and ReplaceStop attaches then stops.
        /// A descendant stop still allows ancestor exit hooks, but Continue
        /// cannot cancel the stop. Enum hooks describe the same node, so a
        /// skip, stop or replacement from an inner hook ends its remaining hooks.
        /// Untyped node hooks always enclose the visit and return no action.
        /// Use a union hook such as exit_expr for changes between node kinds.
        /// Prepare semantic information before returning newly generated nodes.
        pub trait TraverseMut<'a, State = (), B = Brand<'static>> {
            /// Whether traversal enters pure TypeScript type subtrees.
            const VISIT_TS_TYPES: bool = true;

            #[inline]
            fn enter_node(&mut self, node: NodeId<B>, ctx: &mut TraverseMutCtx<'_, 'a, State, B>) {}
            #[inline]
            fn exit_node(&mut self, node: NodeId<B>, ctx: &mut TraverseMutCtx<'_, 'a, State, B>) {}
            #hooks
        }

        /// Returns the disposition of the current node to its owning slot.
        /// Parents attach replacements before revisiting for ReplaceContinue.
        /// A direct root caller must do the same through its root setter.
        /// Skip is consumed at the node boundary and returned as Continue.
        pub trait TraverseMutWith<'a, State = (), B = Brand<'static>>: Sized {
            fn traverse_mut_with<T: ?Sized + TraverseMut<'a, State, B>>(
                self, traverser: &mut T, ctx: &mut TraverseMutCtx<'_, 'a, State, B>,
            ) -> TraverseAction<Self>;
        }
        #impls
        #walks
    }
}

fn generate_mut_enum_dispatch(node: &crate::schema::AstEnum, schema: &Schema) -> TokenStream {
    let node_kind = node_kind_access(quote!(ctx.ast), quote!(node.0));
    let mut arms = TokenStream::new();
    let mut seen = HashSet::new();
    for variant in &node.variants {
        let Some(type_id) = variant.type_id else {
            continue;
        };
        let ty = &schema.types[type_id];
        let inner = ty.repr_ident(schema);
        let walk = format_ident!("walk_mut_{}", ty.name().to_case(Case::Snake));
        let dispatch = quote!(#walk(#inner(node.0), traverser, ctx));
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
                        let concrete = #concrete(node.0);
                        if concrete.#getter(ctx.ast) == #declaration {
                            #concrete_walk(concrete, traverser, ctx)
                        } else { #dispatch }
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
    // SAFETY: Typed wrappers can only be created by typed AST constructors for
    // this AST, so their node ID indexes initialized node data and its kind
    // belongs to this union. This matches the `Traverse` and `VisitMut` dispatch.
    quote! {
        match #node_kind {
            #arms
            _ => unsafe { std::hint::unreachable_unchecked() },
        }
    }
}

fn generate_wasm_extra_read(field_ty: &AstType, schema: &Schema) -> TokenStream {
    match field_ty {
        AstType::Struct(_) | AstType::Enum(_) => {
            let ty = field_ty.repr_ident(schema);
            quote!(#ty(NodeId::new(ast.read_list_slot(offset))))
        }
        AstType::SubRange(_) => quote! {{
            let (start, end) = ast.read_extra_pair(offset);
            SubRange::new(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end))
        }},
        AstType::Option(option) => match &schema.types[option.inner_type_id] {
            AstType::Struct(_) | AstType::Enum(_) => {
                let ty = schema.types[option.inner_type_id].repr_ident(schema);
                quote! {{
                    let raw = ast.read_list_slot(offset);
                    (raw != u32::MAX).then(|| #ty(NodeId::new(raw)))
                }}
            }
            AstType::SubRange(_) => quote! {{
                let (start, end) = ast.read_extra_pair(offset);
                (start != u32::MAX || end != u32::MAX)
                    .then(|| SubRange::new(ExtraDataId::from_raw(start), ExtraDataId::from_raw(end)))
            }},
            other => unreachable!(
                "unexpected visited Wasm extra-data option: {}",
                other.name()
            ),
        },
        AstType::Primitive(p) => {
            unreachable!("unexpected visited Wasm extra-data primitive: {}", p.name)
        }
    }
}

fn generate_wasm_extra_write(field_ty: &AstType, index: usize, schema: &Schema) -> TokenStream {
    match field_ty {
        AstType::Struct(_) | AstType::Enum(_) => quote! {
            unsafe {
                visitor.ast().write_extra_unit_cold(_extra_start, #index, field_value.node_id().raw());
            }
        },
        AstType::SubRange(_) => quote! {
            unsafe {
                visitor.ast().write_extra_pair_cold(
                    _extra_start,
                    #index,
                    field_value.start.raw(),
                    field_value.end.raw(),
                );
            }
        },
        AstType::Option(option) => match &schema.types[option.inner_type_id] {
            AstType::Struct(_) | AstType::Enum(_) => quote! {
                unsafe {
                    visitor.ast().write_extra_unit_cold(
                        _extra_start,
                        #index,
                        field_value.map_or(u32::MAX, |node| node.node_id().raw()),
                    );
                }
            },
            AstType::SubRange(_) => quote! {
                let (start, end) = field_value.map_or(
                    (u32::MAX, u32::MAX),
                    |range| (range.start.raw(), range.end.raw()),
                );
                unsafe {
                    visitor.ast().write_extra_pair_cold(_extra_start, #index, start, end);
                }
            },
            other => unreachable!(
                "unexpected visited Wasm extra-data option: {}",
                other.name()
            ),
        },
        AstType::Primitive(p) => {
            unreachable!("unexpected visited Wasm extra-data primitive: {}", p.name)
        }
    }
}

fn should_visit_type(type_id: TypeId, schema: &Schema) -> bool {
    match &schema.types[type_id] {
        AstType::Struct(_) | AstType::Enum(_) => true,
        AstType::SubRange(ast) => should_visit_type(ast.inner_type_id, schema),
        AstType::Option(ast) => should_visit_type(ast.inner_type_id, schema),
        AstType::Primitive(_) => false,
    }
}
