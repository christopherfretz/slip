// N7: allowlisted `PartialEq`/`Debug` derives read every element unmetered.
use std::cell::Cell;
mod metered {
    use std::cell::Cell;
    #[derive(Clone, Copy, PartialEq, Debug)]
    pub(super) struct MeteredSlice<'a, T> { slice: &'a [T], steps: &'a Cell<u64> }
    impl<'a, T> MeteredSlice<'a, T> {
        pub(super) fn new(slice: &'a [T], steps: &'a Cell<u64>) -> Self { Self { slice, steps } }
    }
}
fn main() {
    let steps = Cell::new(0);
    let v = [1u8, 2, 3];
    let a = metered::MeteredSlice::new(&v, &steps);
    let b = metered::MeteredSlice::new(&v, &steps);
    let eq = a == b;
    let s = format!("{a:?}");
    assert!(eq && s.contains("3"));
    assert_eq!(steps.get(), 0);
    println!("n7 bypass: compare + Debug, {} counted", steps.get());
}
