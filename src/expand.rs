use proc_macro2::{Span, TokenStream};
use syn::{Error, Ident, spanned::Spanned};

use crate::{
    NewTypeAttr, NewTypeCtorAttr, ProvideAttr,
    variants::{ErrorAttr, display_impl, from_impl, source_arm},
};

#[derive(Clone, Copy)]
enum SourceType<'a> {
    From(&'a syn::Type),
    Normal,
}

pub(super) fn newtype_error(input: syn::DeriveInput) -> syn::Result<TokenStream> {
    let syn::Data::Enum(data_enum) = input.data else {
        return Err(Error::new(
            Span::call_site(),
            "NewtypeError can only derived for enum.",
        ));
    };
    let mut newtype_attr = None;
    let mut provide_attr = ProvideAttr {
        location: None,
        backtrace: None,
    };
    let mut newtype_ctor_attr = None;
    let mut newtype_attrs: Vec<syn::Meta> = Vec::with_capacity(input.attrs.len() - 2);
    let mut deref_path = false;
    for attr in input.attrs {
        if attr.path().is_ident("newtype") {
            if newtype_attr.is_some() {
                return Err(Error::new(
                    attr.span(),
                    "#[newtype] attr cannot signed twice.",
                ));
            }
            newtype_attr = Some(attr.parse_args::<NewTypeAttr>()?)
        } else if attr.path().is_ident("provide") {
            let attr = attr.parse_args::<ProvideAttr>()?;
            if let Some(location) = attr.location {
                if provide_attr.location.is_some() {
                    return Err(Error::new(
                        location.span(),
                        "`location` cannot provided twice.",
                    ));
                }
                provide_attr.location = Some(location)
            }
            if let Some(backtrace) = attr.backtrace {
                if provide_attr.backtrace.is_some() {
                    return Err(Error::new(
                        backtrace.span(),
                        "`backtrace` cannot provided twice.",
                    ));
                }
                provide_attr.backtrace = Some(backtrace)
            }
        } else if attr.path().is_ident("newtype_ctor") {
            if newtype_ctor_attr.is_some() {
                return Err(Error::new(
                    attr.span(),
                    "#[newtype_ctor] attr cannot signed twice.",
                ));
            }
            newtype_ctor_attr = Some(attr.parse_args::<NewTypeCtorAttr>()?)
        } else if attr.path().is_ident("newtype_attr") {
            newtype_attrs.push(attr.parse_args()?);
        } else if attr.path().is_ident("newtype_deref") {
            attr.meta.require_path_only()?;
            deref_path = true;
        }
    }
    let Some(newtype_attr) = newtype_attr else {
        return Err(Error::new(
            Span::call_site(),
            "missing required #[newtype] attribute, e.g. #[newtype(pub struct Error)]",
        ));
    };
    let Some(newtype_ctor_attr) = newtype_ctor_attr else {
        return Err(Error::new(
            Span::call_site(),
            "missing required #[newtype_ctor] attribute, e.g. #[newtype_ctor(fn new)]",
        ));
    };
    if provide_attr.backtrace.is_some()
        && let NewTypeCtorAttr::Fn {
            k_const: Some(kw), ..
        } = newtype_ctor_attr
    {
        return Err(Error::new(
            kw.span,
            "provide `backtrace` is conflict with const constructor",
        ));
    }
    let error_ident = Ident::new("error", Span::mixed_site());
    let deref_impl = deref_path.then(|| {
        deref_impl(
            &newtype_attr.newtype,
            &input.ident,
            &input.generics,
            &error_ident,
        )
    });
    let struct_body = newtype_attr.struct_body(
        &error_ident,
        &input.ident,
        &input.generics,
        &provide_attr,
        &newtype_attrs,
    );
    let constructor_impl = newtype_ctor_attr.ctor_body(
        &input.ident,
        &input.generics,
        &newtype_attr.newtype,
        &error_ident,
        &provide_attr,
    );
    let mut from_impls = Vec::with_capacity(data_enum.variants.len());
    let mut source_arms = Vec::with_capacity(data_enum.variants.len());
    let formatter = Ident::new("_formatter", Span::mixed_site());
    let mut display_arms = Vec::with_capacity(data_enum.variants.len());
    for variant in &data_enum.variants {
        let mut error_attr = None;
        for attr in &variant.attrs {
            if attr.path().is_ident("error") {
                if error_attr.is_some() {
                    return Err(Error::new(
                        attr.span(),
                        "#[error] attr cannot signed twice.",
                    ));
                }
                error_attr = Some(if let Ok(meta) = attr.meta.require_name_value() {
                    if let syn::Expr::Lit(expr) = &meta.value
                        && let syn::Lit::Str(lit_str) = &expr.lit
                    {
                        ErrorAttr::Fn(lit_str.parse()?)
                    } else {
                        return Err(Error::new(
                            meta.value.span(),
                            "expected string literal function path",
                        ));
                    }
                } else {
                    ErrorAttr::Fmt(attr.parse_args()?)
                });
            }
        }
        let Some(error_attr) = error_attr else {
            return Err(Error::new(
                variant.span(),
                "#[error] attr required. e.g. #[error(\"this is an error.\")]",
            ));
        };
        display_arms.push(error_attr.display_arm(&input.ident, variant, &formatter)?);
        let variant_ident = &variant.ident;
        let mut source_field = None;
        let mut source_type = None;
        let mut extra_members = vec![];
        for (member, field) in variant.fields.members().zip(variant.fields.iter()) {
            for attr in &field.attrs {
                if attr.path().is_ident("from") {
                    if source_type.is_some() {
                        return Err(Error::new(
                            attr.span(),
                            "#[from] and #[source] attr cannot signed twice.",
                        ));
                    }
                    source_type = Some(SourceType::From(&field.ty));
                } else if attr.path().is_ident("source") {
                    if source_type.is_some() {
                        return Err(Error::new(
                            attr.span(),
                            "#[from] and #[source] attr cannot signed twice.",
                        ));
                    }
                    extra_members.clear();
                    source_type = Some(SourceType::Normal)
                }
            }
            match source_field {
                Some((_, SourceType::From(_))) => {
                    extra_members.push(member);
                }
                Some((_, SourceType::Normal)) => {}
                None => {
                    if let Some(source_type) = source_type {
                        source_field = Some((member, source_type))
                    } else {
                        extra_members.push(member);
                    }
                }
            }
        }
        if let Some(source_field) = source_field {
            match source_field {
                (from_member, SourceType::From(from_ty)) => {
                    source_arms.push(source_arm(&input.ident, variant_ident, &from_member));
                    from_impls.push(from_impl(
                        &input.ident,
                        &input.generics,
                        variant_ident,
                        &from_member,
                        from_ty,
                        &extra_members,
                    ))
                }
                (source_member, SourceType::Normal) => {
                    source_arms.push(source_arm(&input.ident, variant_ident, &source_member));
                }
            }
        }
    }
    let display_impl = display_impl(
        &newtype_attr.newtype,
        &input.generics,
        &formatter,
        &error_ident,
        &display_arms,
    );
    let provide_method = provide_attr.provide_method();
    let error_impl = error_impl(
        &newtype_attr.newtype,
        &input.generics,
        &error_ident,
        source_arms,
        provide_method,
    );
    Ok(quote::quote! {
        #(#from_impls)*

        #struct_body

        #deref_impl

        #constructor_impl

        #display_impl

        #error_impl
    })
}

fn error_impl(
    newtype: &Ident,
    generics: &syn::Generics,
    error_ident: &Ident,
    source_arms: Vec<syn::Arm>,
    provide_method: Option<syn::ItemFn>,
) -> syn::ItemImpl {
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    let source_method: Option<syn::ItemFn> = if source_arms.is_empty() {
        None
    } else {
        Some(syn::parse_quote! {
            fn source(&self) -> ::core::option::Option<&(dyn ::core::error::Error + 'static)> {
                match &self.#error_ident {
                    #(#source_arms,)*
                    _ => None
                }
            }
        })
    };
    syn::parse_quote! {
        impl #impl_generics ::core::error::Error for #newtype #ty_generics #where_clause {
            #source_method

            #provide_method
        }
    }
}

fn deref_impl(
    newtype: &Ident,
    ty: &Ident,
    generics: &syn::Generics,
    error_ident: &Ident,
) -> syn::ItemImpl {
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    syn::parse_quote! {
        impl #impl_generics ::core::ops::Deref for #newtype #ty_generics #where_clause {
            type Target = #ty #ty_generics;
            fn deref(&self) -> &Self::Target {
                &self.#error_ident
            }
        }
    }
}
