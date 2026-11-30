//! What the tests of `slip_exec` share: where they make their scratch
//! directories (`spec/harness.md` §11.5).

#![allow(dead_code, reason = "each test file uses a part")]

#[path = "../../../slip_kiln/tests/common/work_root.rs"]
pub mod work_root;

/// The rule for a test that needs an installed tool (`spec/harness.md` §1
/// principle 3), one file with xtask's.
#[path = "../../../../xtask/src/tools.rs"]
pub mod tools;

use std::path::PathBuf;

/// The directory under which a test makes its scratch directories: under
/// `$SLIP_TEST_ROOT` when set, else `CARGO_TARGET_TMPDIR`
/// ([`work_root::work_root_or`]).
pub fn work_root() -> PathBuf {
    work_root::work_root_or(env!("CARGO_TARGET_TMPDIR"))
}
