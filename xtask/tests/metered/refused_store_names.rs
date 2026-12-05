//! WA-1 of re-check 2, the two shapes rustc refuses while it resolves
//! names: kernel A defines no trait for an outside store to implement, and
//! the type its lists count with is private to it.
#![forbid(unsafe_code)]

#[path = "kernel_digest.rs"]
mod metered;

/// The store of re-check 2's `store_bypass.rs`: it rescans in `push`.
struct Spy(Vec<u32>);

// The kernel defines no trait to implement.
impl metered::ListStore<u32> for Spy { //~ E0405
    fn push(&mut self, item: u32) {
        std::hint::black_box(self.0.iter().any(|&p| p == item));
        self.0.push(item);
    }
}

fn main() {
    // The meter type itself is private to the kernel.
    let _ = metered::Meter::unbound(); //~ E0603
    let _ = Spy(Vec::new());
}
