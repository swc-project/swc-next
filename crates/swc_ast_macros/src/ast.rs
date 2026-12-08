use proc_macro2::TokenStream;
use quote::quote;
use syn::{Item, ItemEnum, ItemStruct};

pub fn expand_ast(repr: bool, nested: bool, item: Item) -> TokenStream {
    assert!(!nested || repr, "`nested` requires `repr`");
    match item {
        Item::Enum(item_enum) => expand_enum(item_enum),
        Item::Struct(item_struct) if !repr && !nested => expand_struct(item_struct),
        Item::Struct(_) => panic!("`#[ast(repr)]` is only valid on AST enums"),
        _ => panic!("AST type must be enum or struct"),
    }
}

fn expand_handle(name: syn::Ident) -> TokenStream {
    let name_str = name.to_string();
    quote! {
        #[repr(transparent)]
        pub struct #name<B = crate::brand::Brand<'static>>(pub(crate) crate::NodeId<B>);

        impl<B> ::core::clone::Clone for #name<B> {
            #[inline(always)]
            fn clone(&self) -> Self {
                *self
            }
        }

        impl<B> ::core::marker::Copy for #name<B> {}

        impl<B> ::core::cmp::PartialEq for #name<B> {
            #[inline(always)]
            fn eq(&self, other: &Self) -> bool {
                self.0 == other.0
            }
        }

        impl<B> ::core::cmp::Eq for #name<B> {}

        impl<B> ::core::hash::Hash for #name<B> {
            #[inline(always)]
            fn hash<H: ::core::hash::Hasher>(&self, state: &mut H) {
                self.0.hash(state);
            }
        }

        impl<B> ::core::fmt::Debug for #name<B> {
            fn fmt(&self, f: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                f.debug_tuple(#name_str).field(&self.0).finish()
            }
        }
    }
}

fn expand_struct(item: ItemStruct) -> TokenStream {
    expand_handle(item.ident)
}

fn expand_enum(item: ItemEnum) -> TokenStream {
    expand_handle(item.ident)
}
