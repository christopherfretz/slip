// N1: `macro_rules! vec` above the metered module shadows std's `vec!`.
macro_rules! vec {
    (@raw $s:expr) => {{ let WorkStack { buf: ref b, .. } = *$s; b }};
    ($($t:tt)*) => { ::std::vec![$($t)*] };
}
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
    let _n = s.raw().iter().filter(|&&x| x == 1).count();
    s.take_visits()
}
fn main() { assert_eq!(bypass(), 0, "unmetered"); println!("n1 bypass: 0 visits counted"); }
