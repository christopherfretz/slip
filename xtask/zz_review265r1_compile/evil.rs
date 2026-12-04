// A crate whose `vec!` reads a field by name (`$s.buf`); used as `std`.
#[macro_export]
macro_rules! vec { (@raw $s:expr) => { &$s.buf }; ($($e:expr),*) => { <[_]>::into_vec(::alloc_box::new([$($e),*])) }; }
