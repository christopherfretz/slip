//! WA-1 of re-check 2, the reused buffer: it is moved into the chain list,
//! so the caller keeps no way to the elements pushed into it. (Refused by
//! the borrow checker, which runs only when the types are right: its own
//! model.)
#![forbid(unsafe_code)]

#[path = "kernel_digest.rs"]
mod metered;

use metered::{ChainList, Steps};

fn main() {
    let steps = Steps::new();
    let mut buf: Vec<u32> = Vec::new();
    let alias = &mut buf;
    let mut out = ChainList::with_buffer(buf, &steps); //~ E0505
    out.push(1);
    // A scan of the buffer through a borrow taken before the move.
    let _ = alias.contains(&1);
    let _ = out.finish();
    let buf2: Vec<u32> = Vec::new();
    let held = ChainList::with_buffer(buf2, &steps);
    let _ = buf2.len(); //~ E0382
    let _ = held.len();
}
