
pub use ::std::*;
pub mod cell { pub struct Cell<T>(pub T); impl<T: Copy> Cell<T> { pub fn new(t: T) -> Self { Cell(t) } pub fn get(&self) -> T { self.0 } } }
