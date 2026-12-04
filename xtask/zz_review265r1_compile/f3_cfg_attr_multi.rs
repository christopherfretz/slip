// `#[cfg_attr(pred, allow(..), cfg(..))]`: a second attribute rides behind the allowed first.
mod metered {
    pub(super) struct S { v: Vec<u8> }
    impl S {
        pub(super) fn new() -> Self { S { v: vec![1, 2, 3] } }
        #[cfg_attr(all(), allow(dead_code), cfg(any()))]
        pub(super) fn len(&self) -> usize { self.v.len() }
        #[cfg_attr(all(), allow(dead_code), cfg(all()))]
        pub(super) fn raw(&self) -> &[u8] { &self.v }
    }
}
fn main() { let s = metered::S::new(); println!("{}", s.raw().len()); }
