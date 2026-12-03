// C13 (control, must FAIL to compile): a field-name macro used OUTSIDE the
// module on a private field (the 235c E5b shape once the field is private).
mod metered {
    pub(crate) struct WorkStack<T> { buf: Vec<T> }
    impl<T> WorkStack<T> { pub(crate) fn new(x: T) -> Self { Self { buf: vec![x] } } }
}
macro_rules! fld { ($r:expr, $f:ident) => { $r.$f } }
fn main() { let s = metered::WorkStack::new(1u8); let _ = fld!(s, buf).len(); }
