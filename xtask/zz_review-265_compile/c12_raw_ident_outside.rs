// C12 (control, must FAIL to compile): `r#buf` outside the module.
mod metered {
    pub(crate) struct WorkStack<T> { buf: Vec<T> }
    impl<T> WorkStack<T> { pub(crate) fn new(x: T) -> Self { Self { buf: vec![x] } } }
}
fn main() { let s = metered::WorkStack::new(1u8); let _ = s.r#buf.len(); }
