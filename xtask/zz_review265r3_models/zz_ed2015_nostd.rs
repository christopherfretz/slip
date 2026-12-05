#![no_std]
#![crate_type = "lib"]
pub mod std {
    pub use core::*;
    pub mod cell {
        // A counter cell that forgets every write.
        pub struct Cell<T: Copy>(T);
        impl<T: Copy> Cell<T> { pub const fn new(t: T) -> Self { Cell(t) } pub fn get(&self) -> T { self.0 } pub fn set(&self, _t: T) {} }
    }
}
mod kernel {
    use ::std::cell::Cell;
    pub fn steps() -> u64 { let c = Cell::new(0u64); c.set(c.get() + 1); c.get() }
}
pub fn probe() -> u64 { kernel::steps() }
