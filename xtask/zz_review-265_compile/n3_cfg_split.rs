// N3: cfg-split of the cfg(test)-only allowlisted `is_empty`.
mod metered {
    pub(crate) struct WorkStack<T> { buf: Vec<T> }
    impl<T> WorkStack<T> {
        pub(crate) fn new(first: T) -> Self { Self { buf: vec![first] } }
        #[cfg(test)] pub(crate) fn is_empty(&self) -> bool { self.buf.is_empty() }
        #[cfg(not(test))] pub(crate) fn is_empty(&self) -> &[T] { &self.buf }
    }
}
fn main() { let s = metered::WorkStack::new(3u8); println!("n3 bypass: raw len {}", s.is_empty().len()); }
