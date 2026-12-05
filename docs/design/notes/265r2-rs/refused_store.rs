//! WA-1 of re-check 2 (the store bypass) and SF-3 (the count handed to the
//! caller), written outside kernel A: none of it compiles. The two shapes
//! rustc refuses while it resolves names are in `refused_store_names.rs`.
#![forbid(unsafe_code)]

#[path = "kernel_digest.rs"]
mod metered;

use metered::{ChainList, Steps, WorkStack};

fn store(steps: &Steps) {
    // A list of `u32` in an outside store: the list is not generic over one.
    struct Spy;
    let mut out: ChainList<u32> = ChainList::<Spy>::with_buffer(Vec::new(), steps); //~ E0308
    out.push(1);
    // The store is a private `Vec`.
    let _ = out.items.len(); //~ E0616
    let _ = out.items.contains(&1); //~ E0616
    let _: &[u32] = &out.items; //~ E0616
    // No slice, no index, no deref.
    let _ = out.as_slice(); //~ E0599
    let _ = out[0]; //~ E0608
    let _ = out.contains(&1); //~ E0599
}

fn sink(steps: &Steps, stack: &WorkStack<u32>, out: &ChainList<u32>) {
    // TAKE-discard and TAKE-discard2: no function hands the count out to
    // be forwarded or dropped.
    let _ = stack.take_visits(); //~ E0599
    let _ = out.take_visits(); //~ E0599
    // A counter cannot be lowered, set or replaced through a handle.
    steps.n.set(0); //~ E0616
    steps.set(0); //~ E0599
    steps.reset(); //~ E0599
    let _ = steps.share(); //~ E0624
    // A list's own total and its binding are private.
    stack.meter.total.set(0); //~ E0616
    out.meter.total.set(0); //~ E0616
    let _ = stack.meter.sink.take(); //~ E0616
}

fn main() {
    let steps = Steps::new();
    store(&steps);
    sink(&steps, &WorkStack::empty(), &ChainList::with_buffer(Vec::new(), &steps));
}
