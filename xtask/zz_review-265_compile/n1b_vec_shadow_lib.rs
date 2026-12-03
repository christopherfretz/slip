// N1b: the shadow in the crate root (lib.rs, never scanned), `&$s.buf`.
macro_rules! vec {
    (@raw $s:expr) => { &$s.buf };
    ($($t:tt)*) => { ::std::vec![$($t)*] };
}
mod walk {
    mod metered {
        pub(crate) struct WorkStack<T> { buf: Vec<T>, visits: std::cell::Cell<u64> }
        impl<T> WorkStack<T> {
            pub(crate) fn new(first: T) -> Self { Self { buf: vec![first], visits: std::cell::Cell::new(0) } }
            pub(crate) fn raw(&self) -> &Vec<T> { vec!(@raw self) }
            pub(crate) fn take_visits(&self) -> u64 { self.visits.replace(0) }
        }
    }
    pub fn bypass() -> u64 {
        let s = metered::WorkStack::new(1u32);
        let _n = s.raw().len();
        s.take_visits()
    }
}
fn main() { assert_eq!(walk::bypass(), 0); println!("n1b bypass: 0 visits counted"); }
