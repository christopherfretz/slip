//! What the tests of `slip_cli` share: where they write the trees that a
//! front end or `slip` reads (`spec/harness.md` §11.5).

#![allow(dead_code, reason = "each test file uses a part")]

#[path = "../../../slip_kiln/tests/common/work_root.rs"]
pub mod work_root;

#[allow(unused_imports, reason = "the test targets use a subset of the shared root adapters")]
pub use work_root::{folding_checked, folding_root, folding_volume, work_root};
