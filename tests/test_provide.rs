#![feature(error_generic_member_access)]
use newtype_error::NewtypeError;

#[derive(Debug, NewtypeError)]
#[newtype(struct MyError)]
#[newtype_attr(doc = " my error.")]
#[newtype_ctor(fn new)]
#[newtype_deref]
#[provide(location, backtrace)]
enum MyErrorRepr<T: std::fmt::Display>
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

#[test]
fn work() {
    let _ = MyErrorRepr::<&str>::Fmt2(std::fmt::Error, std::marker::PhantomData);
    let _ = MyErrorRepr::<i32>::Io2(std::io::Error::other("oh no!"));
    let fmt_err = MyErrorRepr::<f32>::from(std::fmt::Error);
    let my_error = MyError::new(fmt_err);
    println!("{:?}", my_error.error)
}

#[test]
fn fmt() {
    let s = format!("invalid rdo_lookahead_frames(expected < {0}): {}", i32::MAX);
    assert_eq!(
        "invalid rdo_lookahead_frames(expected < 2147483647): 2147483647",
        s
    );
}
