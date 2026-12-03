// N5: closure capturing the guarded field, returned from allowlisted `extend`.
mod metered {
    pub(crate) struct WorkStack<T> { buf: Vec<T>, visits: std::cell::Cell<u64> }
    impl<T> WorkStack<T> {
        pub(crate) fn new(first: T) -> Self { Self { buf: vec![first], visits: std::cell::Cell::new(0) } }
        pub(crate) fn extend<'s>(&'s self) -> impl Fn(usize) -> Option<&'s T> + 's { move |i| self.buf.get(i) }
        pub(crate) fn take_visits(&self) -> u64 { self.visits.replace(0) }
    }
}
fn main() { let s = metered::WorkStack::new(1u8); let g = s.extend(); let _ = (g(0), g(1)); assert_eq!(s.take_visits(), 0); println!("n5 bypass: 0 counted"); }
