//! What the tests of `slip_exec` share: where they make their scratch
//! directories (`spec/harness.md` §11.5).

#![allow(dead_code, reason = "each test file uses a part")]

#[path = "../../../slip_kiln/tests/common/work_root.rs"]
pub mod work_root;

#[allow(unused_imports, reason = "the test targets use a subset of the shared root adapters")]
// test-scratch: never written: this unchanged provider name leaves its uses visible.
pub use work_root::work_root;

#[path = "../../../../tests/common/oracle.rs"]
pub mod oracle;
#[path = "../../../../tests/common/proc.rs"]
pub mod proc;
#[path = "../../../../tests/common/slot_server.rs"]
pub mod slot_server;
