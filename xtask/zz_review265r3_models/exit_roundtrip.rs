// review-265r3 WA-1 model: the listed "ends the metering" exits used mid-walk.
// Kernel A is the committed file, byte for byte (kernel_digest.rs). Every
// line below is outside the kernel, compiles under -D warnings, and the
// quadratic work it does is counted nowhere.
#![forbid(unsafe_code)]
#[path = "kernel_digest.rs"]
#[allow(dead_code)]
mod metered;
use metered::{ChainList, Steps, WorkStack};

fn main() {
    let n: u32 = 500;
    // WorkStack: take it out through `into_vec`, scan, put it back, re-bind.
    let expr = Steps::new();
    let mut stack = WorkStack::new(0u32);
    stack.bind(&expr);
    let mut uncounted = 0u64;
    for i in 1..n {
        let v = std::mem::take(&mut stack).into_vec();
        uncounted += v.iter().filter(|&&x| x != i).count() as u64; // the rescan
        stack.extend(v);
        stack.bind(&expr); // the fresh stack binds: later honest reads still count
        stack.push(i);
    }
    let pops = std::iter::from_fn(|| stack.pop()).count() as u64;
    println!("workstack: counted={} (pops {}), uncounted={}", expr.get(), pops, uncounted);
    assert_eq!(expr.get(), u64::from(n)); // only the honest pops
    assert_eq!(uncounted, u64::from(n) * u64::from(n - 1) / 2);

    // ChainList: finish, scan, rebuild with the same counter.
    let chain = Steps::new();
    let mut out = ChainList::with_buffer(Vec::new(), &chain);
    let mut uncounted = 0u64;
    for d in 0..n {
        let v = out.finish();
        uncounted += v.iter().filter(|&&p| p == d).count() as u64 + v.len() as u64;
        out = ChainList::with_buffer(Vec::new(), &chain);
        for x in v {
            out.push(x);
        }
        out.push(d);
    }
    println!("chainlist: counted={} visits={} uncounted={}", chain.get(), out.visits(), uncounted);
    assert_eq!((chain.get(), out.visits()), (0, 0));
    assert_eq!(uncounted, u64::from(n) * u64::from(n - 1) / 2);
}
