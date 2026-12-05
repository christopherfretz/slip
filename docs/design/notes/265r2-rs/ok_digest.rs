//! Positive control for kernel A (design 265r2): the counted spellings
//! compile under `-D warnings`, and the counts are what §3.3 says.
#![forbid(unsafe_code)]

#[path = "kernel_digest.rs"]
mod metered;

use metered::{ChainList, Steps, WorkStack};

fn main() {
    // WA-store-push's rescan, written the only way an outside file can:
    // through `iter`. n = 500 costs 0 + 1 + ... + 499 = 124,750 steps, the
    // number re-check 2 measured as uncounted.
    let chain = Steps::new();
    let mut out = ChainList::with_buffer(Vec::new(), &chain);
    for d in 0..500u32 {
        std::hint::black_box(out.iter().any(|&p| p == d));
        out.push(d);
    }
    assert_eq!(chain.get(), 124_750);
    assert_eq!(out.visits(), 124_750);
    // `len` reads no element and costs nothing.
    assert_eq!(out.len(), 500);
    assert_eq!(chain.get(), 124_750);
    // The buffer comes back; a reused one starts empty.
    let buf = out.finish();
    assert_eq!(buf.len(), 500);
    let again = ChainList::with_buffer(buf, &chain);
    assert_eq!(again.len(), 0);
    assert!(again.finish().capacity() >= 500);

    // A stack counts its reads from the start; `bind` delivers them.
    let expr = Steps::new();
    let mut stack: WorkStack<u32> = WorkStack::new(1);
    stack.extend([2, 3, 4]);
    assert_eq!(stack.pop(), Some(4));
    assert_eq!(stack.iter().count(), 3);
    assert_eq!(expr.get(), 0);
    stack.bind(&expr);
    assert_eq!(expr.get(), 4);
    // Bound: each read is in the counter at once.
    for _ in &stack {}
    assert_eq!(expr.get(), 7);
    // TAKE-discard2: forward the honest count, rescan, discard. There is
    // nothing to discard with. A second `bind`, to a throwaway counter,
    // changes nothing: the rescan is in the first counter.
    let throwaway = Steps::new();
    stack.bind(&throwaway);
    std::hint::black_box(stack.iter().any(|&x| x == 0));
    assert_eq!(expr.get(), 10);
    assert_eq!(throwaway.get(), 0);
    // An iterator made before the binding counts into it too.
    let late: WorkStack<u32> = WorkStack::default();
    let mut s2 = WorkStack::with_capacity(2);
    s2.push(7u32);
    s2.push(8);
    let mut it = s2.iter();
    it.next();
    s2.bind(&expr);
    it.next();
    assert_eq!(expr.get(), 12);
    // `clear` keeps the binding and the counts.
    s2.clear();
    assert_eq!((s2.len(), expr.get()), (0, 12));
    s2.push(9);
    assert_eq!(s2.pop(), Some(9));
    assert_eq!(expr.get(), 13);
    assert!(s2.capacity() >= 2);
    assert_eq!(late.into_vec(), Vec::<u32>::new());
    // A counter only grows.
    expr.add(5);
    assert_eq!(expr.get(), 18);
    assert_eq!(Steps::default().get(), 0);
    println!("chain steps {} expr steps {}", chain.get(), expr.get());
}
