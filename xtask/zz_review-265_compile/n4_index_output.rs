// N4: allowlisted `Index<usize>` with `Output = [T]`.
use std::cell::Cell;
mod metered {
    use std::cell::Cell;
    use std::ops::Index;
    pub(super) struct MeteredSlice<'a, T> { slice: &'a [T], steps: &'a Cell<u64> }
    impl<'a, T> MeteredSlice<'a, T> {
        pub(super) fn new(slice: &'a [T], steps: &'a Cell<u64>) -> Self { Self { slice, steps } }
    }
    impl<T> Index<usize> for MeteredSlice<'_, T> {
        type Output = [T];
        fn index(&self, _i: usize) -> &[T] { self.steps.set(self.steps.get() + 1); self.slice }
    }
}
fn main() {
    let steps = Cell::new(0);
    let v = [1u8, 2, 3, 4, 5, 6, 7, 8];
    let m = metered::MeteredSlice::new(&v, &steps);
    let n = m[0].iter().filter(|&&x| x > 0).count();
    assert_eq!((n, steps.get()), (8, 1));
    println!("n4 bypass: 8 visited, {} counted", steps.get());
}
