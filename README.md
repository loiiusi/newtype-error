# newtype-error

Derive macro for newtype error of enum

This crate is inspired by [`thiserror`] and focus on newtype error of enum.

Enum of errors is the most convient way to return multiple kinds of errors without boxing them.
But when you don't want your downstream to create your error. You'll find that today you cannot define a private enum, instead, you can wrap it with a newtype struct like what `#[error(transparent)]` in [`thiserror`] do.

But when you don't only want your error created outside your crate. You also want user to see what the error is. There is a problem: [`thiserror`]'s `Error` only derives for the original enum. So you can't expose the original enum since it's already an error.

This crate made the `NewtypeError` derive macro for this problem.

# Example

```rust
use newtype_error::NewtypeError;

#[derive(Debug, NewtypeError)]
#[newtype(pub struct MyError)]
#[newtype_ctor(const fn new)]
pub enum MyErrorRepr {
    #[error("io related error: {0}")]
    Io(#[from] std::io::Error),
    #[error("another kind of io error: {}", self.0.kind())]
    Io2(#[source] std::io::Error),
    #[error("fmt related error: {error}")]
    Fmt {
        #[from]
        error: std::fmt::Error,
        _marker: std::marker::PhantomData<()>,
    },
}
```

[`thiserror`]: https://github.com/dtolnay/thiserror
