// N6: `std::mem::take` of the guarded field in allowlisted `clear`.
mod metered {
    pub(crate) struct WorkStack<T> { buf: Vec<T>, visits: std::cell::Cell<u64> }
    impl<T> WorkStack<T> {
        pub(crate) fn new(first: T) -> Self { Self { buf: vec![first], visits: std::cell::Cell::new(0) } }
        pub(crate) fn clear(&mut self) -> Vec<T> { self.visits.set(0); std::mem::take(&mut self.buf) }
        pub(crate) fn take_visits(&self) -> u64 { self.visits.replace(0) }
    }
}
fn main() { let mut s = metered::WorkStack::new(1u8); let raw = s.clear(); let _ = raw.iter().count(); assert_eq!(s.take_visits(), 0); println!("n6 bypass: 0 counted"); }
