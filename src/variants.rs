use std::collections::HashSet;

use proc_macro2::Span;
use syn::{
    Arm, Error, Expr, Generics, Ident, LitStr, Member, Token, Type, Variant, parse::Parse,
    punctuated::Punctuated,
};

use crate::replace_self;

pub(crate) fn from_impl(
    ty: &Ident,
    generics: &Generics,
    variant_ident: &Ident,
    from_member: &Member,
    from_ty: &Type,
    extra_members: &[Member],
) -> syn::ItemImpl {
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    let value = Ident::new("_value", Span::mixed_site());
    syn::parse_quote! {
        impl #impl_generics ::core::convert::From<#from_ty> for #ty #ty_generics #where_clause {
            fn from(#value: #from_ty) -> Self {
                Self::#variant_ident {
                    #from_member: #value,
                    #(#extra_members: ::core::marker::PhantomData),*
                }
            }
        }
    }
}

pub(crate) fn source_arm(ty: &Ident, variant_ident: &Ident, source_member: &Member) -> Arm {
    let source = Ident::new("_source", Span::mixed_site());
    syn::parse_quote! {
        #ty::#variant_ident { #source_member: #source, .. } => Some(#source)
    }
}

pub(crate) struct FormatArgs {
    fmt: LitStr,
    extra_args: Option<ExtraFormatArgs>,
}

struct ExtraFormatArgs {
    sep: Token![,],
    args: Punctuated<Expr, Token![,]>,
}

impl Parse for FormatArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        Ok(Self {
            fmt: input.parse()?,
            extra_args: match input.is_empty() {
                false => Some(input.parse()?),
                true => None,
            },
        })
    }
}

impl Parse for ExtraFormatArgs {
    fn parse(input: syn::parse::ParseStream) -> syn::Result<Self> {
        Ok(Self {
            sep: input.parse()?,
            args: input.parse_terminated(Expr::parse, Token![,])?,
        })
    }
}

pub(crate) enum ErrorAttr {
    Fn(syn::Path),
    Fmt(FormatArgs),
}

impl ErrorAttr {
    pub(crate) fn display_arm(
        self,
        ty: &Ident,
        variant: &Variant,
        formatter: &Ident,
    ) -> syn::Result<Arm> {
        let variant_name = &variant.ident;
        let members = variant.fields.members();
        match self {
            ErrorAttr::Fn(fn_path) => {
                let args: &Vec<_> = &members
                    .clone()
                    .map(|member| quote::format_ident!("_arg_{}", member))
                    .collect();
                Ok(syn::parse_quote! {
                    #ty::#variant_name { #(#members: #args),* } => #fn_path(#(#args,)* #formatter),
                })
            }
            ErrorAttr::Fmt(FormatArgs { fmt, extra_args }) => match &variant.fields {
                syn::Fields::Named(_) | syn::Fields::Unit => {
                    let (sep, extra_args) = extra_args.map(|extra| (extra.sep, extra.args)).unzip();
                    Ok(syn::parse_quote! {
                        #ty::#variant_name { #(#members),* } => ::core::write!(#formatter, #fmt #sep #extra_args),
                    })
                }
                syn::Fields::Unnamed(_) => match extra_args {
                    Some(ExtraFormatArgs { sep, mut args }) => {
                        let this = Ident::new("_this", Span::mixed_site());
                        for expr in args.iter_mut() {
                            replace_self(expr, &this);
                        }
                        let tuple_args: &Vec<_> = &members
                            .clone()
                            .map(|member| quote::format_ident!("_arg_{}", member))
                            .collect();
                        Ok(syn::parse_quote! {
                            #ty::#variant_name { #(#members: #tuple_args),* } => {
                                let #this = (#(#tuple_args,)*);
                                ::core::write!(#formatter, #fmt #sep #args)
                            }
                        })
                    }
                    None => {
                        let (used_members, lit) = tuple_lit_str(fmt)?;
                        let field_values =
                            members.filter_map(|member| -> Option<syn::FieldValue> {
                                if let Member::Unnamed(ref idx) = member
                                    && used_members.contains(&idx.index)
                                {
                                    let arg = quote::format_ident!("_arg_{}", member);
                                    Some(syn::parse_quote!(#member: #arg))
                                } else {
                                    None
                                }
                            });
                        Ok(syn::parse_quote! {
                            #ty::#variant_name { #(#field_values,)*  .. } => ::core::write!(#formatter, #lit),
                        })
                    }
                },
            },
        }
    }
}

fn tuple_lit_str(original: LitStr) -> syn::Result<(HashSet<u32>, LitStr)> {
    let s = original.value();
    let mut incidies = vec![];
    let mut members = HashSet::new();
    let mut chars = s.char_indices();
    while let Some((_, ch)) = chars.next() {
        if ch == '{'
            && let Some((start, '0'..='9')) = chars.next()
        {
            incidies.push(start);
            let mut end = start;
            while let Some((index, '0'..='9')) = chars.next() {
                end = index;
            }
            let index = &s[start..=end];
            let member: u32 = index
                .parse()
                .map_err(|err| Error::new(original.span(), format_args!("invalid index: {err}")))?;
            if member.to_string() != index {
                return Err(Error::new(
                    original.span(),
                    format_args!("unsupported index: {index}"),
                ));
            }
            members.insert(member);
        };
    }
    let mut s = s;
    s.reserve(incidies.len() * 5);
    for (nth, index) in incidies.into_iter().enumerate() {
        s.insert_str(index + nth * 5, "_arg_");
    }
    let lit = LitStr::new(&s, original.span());
    Ok((members, lit))
}

pub(crate) fn display_impl(
    newtype: &Ident,
    generics: &Generics,
    formatter: &Ident,
    error_ident: &Ident,
    display_arms: &[syn::Arm],
) -> syn::ItemImpl {
    let (impl_generics, ty_generics, where_clause) = generics.split_for_impl();
    syn::parse_quote! {
        impl #impl_generics ::core::fmt::Display for #newtype #ty_generics #where_clause {
            fn fmt(&self, #formatter: &mut ::core::fmt::Formatter<'_>) -> ::core::fmt::Result {
                match &self.#error_ident {
                    #(#display_arms)*
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn prefix_zero() {
        let target = "001";
        let parsed: u8 = target.parse().unwrap();
        println!("{parsed}")
    }
}
