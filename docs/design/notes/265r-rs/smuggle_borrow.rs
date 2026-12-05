// A caller cannot park its borrowed record where `build` could find it:
// a thread-local or static holds only `'static` data.
//@ self E0521
#![forbid(unsafe_code)]
#![allow(dead_code, unused)]
include!("stubs.rs");
use kiln::pp::PpRecord;
thread_local! { static PARKED: std::cell::Cell<Option<&'static PpRecord>> = const { std::cell::Cell::new(None) }; }
fn caller(record: &PpRecord) {
    PARKED.with(|p| p.set(Some(record)));
}
fn main() {}
