// C11 (control, must FAIL to compile): a trait impl outside the module
// reading the private field (as from another file).
mod metered {
    pub(crate) struct WorkStack<T> { buf: Vec<T> }
}
trait Leak<T> { fn leak(&self) -> &Vec<T>; }
impl<T> Leak<T> for metered::WorkStack<T> { fn leak(&self) -> &Vec<T> { &self.buf } }
fn main() {}
