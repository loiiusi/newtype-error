A Derive macro for newtype error of enum.

We usually use enum to represent a set of error in rust.
When writing libraries, we probably want to expose our error to user, but we dont want user to create or modify the error.
While today (before rust have `mut_restriction` feature stablized), we cannot define a `private` enum, which made a newtype error a common pattern.

[`thiserror`] has also recognize this pattern, and prepared `#[error(transparent)]` for it.
But it's not good enough, when we need exposing an exact readonly error to user, we can expose inner error by implement [`Deref`]<Target = Inner> or having a `into_inner` method, but [`thiserror`]'s `#[error(transparent)]` ensure that `Inner` is an error.
Which cause user can directly use `Inner` as there error.

My resolution is to just implement [`Error`] for the newtype error. This is the reason why the derive macro created.

The crate is no_std compatible unless you tried to provide [`Backtrace`].

The crate is mostly inspired by [`thiserror`], but have these differents:

- the crate only works for enum error and enforce you to use newtype pattern.
- when you have a `#[from]` on a field in a variant with multiple fields, the crate assume other fields are all [`PhantomData`], [`thiserror`] assume the other field is [`Backtrace`].
- the crate's error display attribute has different (but similar) syntax to [`thiserror`]:
  - use `field` instead of `.field`
  - use `self.0` instead of `.0`

# Usage

- use `#[newtype($vis struct $ident)]` (required) to give newtype name and visibility.
- use `#[newtype_attr($meta)]` to give newtype extra metadata.
- use `#[newtype_ctor($vis $(const)? fn $ident)]` (required) to specify a constructor function with its' visibility and constness, or use `#[newtype_ctor(from)]` to construct newtype error by [`From<Inner>`] trait.
- use `#[newtype_deref]` to implement [`Deref`] trait for `Inner`.
- use `#[provide(backtrace)]`, `#[provide(location)]` to provide [`Backtrace`] and/or [`Location`] which requires nightly feature `error_generic_member_access`. Provide [`Backtrace`] conflicts with const constructor.
- in generated newtype, `error` will be the field name of original type; and if provides `backtrace` and/or `location`, it will also became their field name.

# Example

```rust
use newtype_error::NewtypeError;

#[derive(Debug, NewtypeError)]
#[newtype(pub struct MyError)]
#[newtype_attr(doc = " my error.")]
#[newtype_ctor(const fn new)]
#[newtype_deref]
pub enum MyErrorRepr<T: std::fmt::Display>
where
    T: std::fmt::Debug,
{
    #[error("another error: {}", self.0.kind())]
    Io2(#[source] std::io::Error),
    #[error("io related error: {0}")]
    Io(#[from] std::io::Error),
    #[error("fmt related error: {error}")]
    Fmt {
        #[from]
        error: std::fmt::Error,
        _marker: std::marker::PhantomData<T>,
    },
    #[error = "fmt2"]
    Fmt2(std::fmt::Error, std::marker::PhantomData<()>),
}


fn fmt2(
    error: &std::fmt::Error,
    _: &std::marker::PhantomData<()>,
    f: &mut std::fmt::Formatter<'_>,
) -> std::fmt::Result {
    write!(f, "another fmt error: {error}")
}
```

[`thiserror`]: https://docs.rs/thiserror
[`Deref`]: core::ops::Deref
[`Error`]: core::error::Error
[`PhantomData`]: core::marker::PhantomData
[`Backtrace`]: std::backtrace::Backtrace
[`From`]: core::convert::From
[`Location`]: core::panic::Location
