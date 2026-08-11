#![doc = include_str!("doc.md")]
use proc_macro2::Span;
use syn::{
    Attribute, DeriveInput, FieldValue, Generics, Ident, Stmt, Token, Visibility, parse::Parse,
    punctuated::Punctuated,
};

struct NewTypeAttr {
    vis: Visibility,
    k_struct: Token![struct],
    newtype: Ident,
}

impl Parse for NewTypeAttr {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        Ok(NewTypeAttr {
            vis: input.parse()?,
            k_struct: input.parse()?,
            newtype: input.parse()?,
        })
    }
}

impl NewTypeAttr {
    fn struct_body(
        &self,
        error_ident: &Ident,
        ty: &Ident,
        generics: &Generics,
        provide_attr: &ProvideAttr,
        newtype_attrs: &[syn::Meta],
    ) -> syn::ItemStruct {
        let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
        let NewTypeAttr {
            vis,
            k_struct,
            newtype,
        } = self;
        let fields = std::iter::once::<syn::Field>(
            syn::parse_quote!(#error_ident: #ty #ty_generics),
        )
        .chain(provide_attr.location.as_ref().map(
            |location| syn::parse_quote!(#location: &'static ::core::panic::Location<'static>),
        ))
        .chain(
            provide_attr
                .backtrace
                .as_ref()
                .map(|backtrace| syn::parse_quote!(#backtrace: ::std::backtrace::Backtrace)),
        );
        syn::parse_quote! {
            #(#[#newtype_attrs])*
            #[::core::derive(::core::fmt::Debug)]
            #vis #k_struct #newtype #impl_generics #where_clause { #(#fields),* }
        }
    }
}

enum NewTypeCtorAttr {
    Fn {
        vis: Visibility,
        k_const: Option<Token![const]>,
        k_fn: Token![fn],
        fn_name: Ident,
    },
    From {
        from: Ident,
    },
}

impl NewTypeCtorAttr {
    fn ctor_body(
        &self,
        ty: &Ident,
        generics: &Generics,
        newtype: &Ident,
        error_ident: &Ident,
        provide_attr: &ProvideAttr,
    ) -> syn::ItemImpl {
        let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
        let error = Ident::new("error", Span::mixed_site());
        let (track_caller, location_field): (Option<Attribute>, Option<FieldValue>) = provide_attr
            .location
            .as_ref()
            .map(|location| {
                (
                    syn::parse_quote!(#[track_caller]),
                    syn::parse_quote!(#location: ::core::panic::Location::caller()),
                )
            })
            .unzip();
        let fields = std::iter::once(syn::parse_quote!(#error_ident: #error))
            .chain(location_field)
            .chain(provide_attr.backtrace.as_ref().map(
                |backtrace| syn::parse_quote!(#backtrace: ::std::backtrace::Backtrace::capture()),
            ));

        match self {
            NewTypeCtorAttr::Fn {
                vis,
                k_const,
                k_fn,
                fn_name,
            } => syn::parse_quote! {
                impl #impl_generics #newtype #ty_generics #where_clause {
                    #track_caller
                    #vis #k_const #k_fn #fn_name(#error: #ty #ty_generics) -> Self {
                        Self { #(#fields),* }
                    }
                }
            },
            NewTypeCtorAttr::From { from } => syn::parse_quote! {
                impl #impl_generics ::core::convert::From<#ty #ty_generics> for #newtype #ty_generics #where_clause {
                    #track_caller
                    fn #from(#error: #ty #ty_generics) -> Self {
                        Self { #(#fields),* }
                    }
                }
            },
        }
    }
}

impl Parse for NewTypeCtorAttr {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        if input.peek(Ident) {
            let ident: Ident = input.parse()?;
            return if ident == "from" {
                Ok(NewTypeCtorAttr::From { from: ident })
            } else {
                Err(syn::Error::new(
                    ident.span(),
                    format_args!("unexpected token: `{ident}`, expected `pub`, `fn`, `from`"),
                ))
            };
        }
        Ok(NewTypeCtorAttr::Fn {
            vis: input.parse()?,
            k_const: input.parse()?,
            k_fn: input.parse()?,
            fn_name: input.parse()?,
        })
    }
}

struct ProvideAttr {
    backtrace: Option<Ident>,
    location: Option<Ident>,
}

impl Parse for ProvideAttr {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        let mut backtrace = None;
        let mut location = None;
        let idents: Punctuated<Ident, Token![,]> =
            input.parse_terminated(Ident::parse, Token![,])?;
        for ident in idents {
            if ident == "backtrace" {
                backtrace = Some(ident);
            } else if ident == "location" {
                location = Some(ident);
            } else {
                return Err(syn::Error::new(
                    ident.span(),
                    format_args!(
                        "unexpected provide argument: `{ident}`, expected `backtrace` or `location`"
                    ),
                ));
            }
        }
        Ok(ProvideAttr {
            backtrace,
            location,
        })
    }
}

impl ProvideAttr {
    fn provide_method(&self) -> Option<syn::ItemFn> {
        if self.backtrace.is_none() && self.location.is_none() {
            return None;
        }
        let request = Ident::new("_request", Span::mixed_site());
        let location_provide = self.location.as_ref().map(|location| -> Stmt {
            syn::parse_quote! {
                #request.provide_ref::<::core::panic::Location<'static>>(self.#location);
            }
        });
        let backtrace_provide = self.backtrace.as_ref().map(|backtrace| -> Stmt {
            syn::parse_quote! {
                #request.provide_ref::<::std::backtrace::Backtrace>(&self.#backtrace);
            }
        });
        Some(syn::parse_quote! {
            fn provide<'a>(&'a self, #request: &mut ::core::error::Request<'a>) {
                #location_provide
                #backtrace_provide
            }
        })
    }
}
fn replace_self(expr: &mut syn::Expr, target: &Ident) {
    use syn::visit_mut::VisitMut;
    struct ReplaceSelf<'a> {
        target: &'a Ident,
    }

    impl VisitMut for ReplaceSelf<'_> {
        fn visit_path_mut(&mut self, i: &mut syn::Path) {
            if i.is_ident("self") {
                *i = self.target.clone().into();
            }
        }
    }

    ReplaceSelf { target }.visit_expr_mut(expr);
}

#[proc_macro_derive(
    NewtypeError,
    attributes(
        newtype,
        newtype_attr,
        newtype_ctor,
        newtype_deref,
        from,
        source,
        error,
        provide
    )
)]
pub fn newtype_error_derive(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input: DeriveInput = syn::parse_macro_input!(input);
    expand::newtype_error(input)
        .unwrap_or_else(syn::Error::into_compile_error)
        .into()
}

mod expand;
mod variants;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_ident() {
        let mut block = syn::Expr::Block(syn::parse_quote!({
            let i = (self + max(self, -1)).sin(self);
            let x = self.fmt();
            let y = self.field;
        }));
        let expected = syn::parse_quote!({
            let i = (this + max(this, -1)).sin(this);
            let x = this.fmt();
            let y = this.field;
        });
        replace_self(
            &mut block,
            &Ident::new("this", proc_macro2::Span::mixed_site()),
        );
        assert_eq!(block, expected)
    }

    #[test]
    fn provide() {
        let attr = ProvideAttr {
            location: Some(Ident::new("location", Span::mixed_site())),
            backtrace: None,
        };
        let item = attr.provide_method().unwrap();
        assert_eq!(
            item,
            syn::parse_quote! {
                fn provide<'a>(&'a self, _request: &mut ::core::error::Request<'a>) {
                    _request.provide_ref::<::core::panic::Location<'static>>(self.location);
                }
            }
        )
    }

    #[test]
    fn optional_token() {
        let opt_field = None::<syn::FieldValue>.into_iter();
        println!(
            "{}",
            quote::quote! {
                struct StructOpt {
                    #(#opt_field),*
                }
            }
        )
    }
}
