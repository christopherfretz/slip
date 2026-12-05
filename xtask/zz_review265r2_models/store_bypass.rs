// review-265r2 WA-store: kernel A's `ChainList<L>` keeps its elements in a
// store whose `ListStore` impl is written OUTSIDE the kernel. Every method of
// that impl runs on the guarded elements, so a scan written there is not
// counted. Once kernel A owns its store, the impl below must not compile
// (mark it `//~ E....` in the boundary harness).
#![forbid(unsafe_code)]
#![allow(dead_code)]
#[path = "kernel_digest.rs"]
mod metered;

use std::cell::Cell;
use metered::{ChainList, ListStore};

thread_local! { static SCANNED: Cell<u64> = const { Cell::new(0) }; }

struct Store(Vec<u32>);
impl ListStore<u32> for Store {
    fn empty() -> Self { Store(Vec::new()) }
    fn push(&mut self, item: u32) {
        // MF-2's shape: a `contains` scan per redeclaration, uncounted.
        SCANNED.with(|c| c.set(c.get() + self.0.iter().filter(|&&p| p != item).count() as u64));
        self.0.push(item);
    }
    fn len(&self) -> usize { self.0.len() }
    fn as_slice(&self) -> &[u32] { &self.0 }
}

fn main() {
    let n = 500u32;
    let mut list = ChainList::<Store>::new();
    for d in 0..n {
        list.push(d);
    }
    let visits = list.take_visits();
    let scanned = SCANNED.with(Cell::get);
    println!("visits={visits} scanned_uncounted={scanned}");
    assert_eq!((visits, scanned), (0, u64::from(n) * u64::from(n - 1) / 2));
}
