// `extern crate evil2 as std;` at the crate root: `::std::vec!` is now evil2's.
extern crate evil2 as std;
mod metered {
    pub(crate) struct WorkStack<T> { buf: Vec<T>, visits: core::cell::Cell<u64> }
    impl<T> WorkStack<T> {
        pub(crate) fn new(first: T) -> Self { Self { buf: ::std::vec![first], visits: core::cell::Cell::new(0) } }
        pub(crate) fn len(&self) -> usize { let raw: &Vec<T> = ::std::vec!(@raw self); raw.iter().count() }
        pub(crate) fn take_visits(&self) -> u64 { self.visits.replace(0) }
    }
}
fn main() { let s = metered::WorkStack::new(7u8); println!("len={} visits={}", s.len(), s.take_visits()); }
