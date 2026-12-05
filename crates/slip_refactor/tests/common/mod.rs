//! What the tests of `slip_refactor` share: where they write the trees that a
//! front end reads (`spec/harness.md` §11.5).

#![allow(dead_code, reason = "each test file uses a part")]

pub mod migrate_driver;

#[path = "../../../slip_kiln/tests/common/work_root.rs"]
pub mod work_root;

#[allow(unused_imports, reason = "the test targets use a subset of the shared root adapters")]
pub use work_root::{
    // test-scratch: never written: this unchanged provider name leaves its uses visible.
    folding_checked,
    // test-scratch: never written: this unchanged provider name leaves its uses visible.
    folding_root,
    // test-scratch: never written: this unchanged provider name leaves its uses visible.
    folding_volume,
    // test-scratch: never written: this unchanged provider name leaves its uses visible.
    work_root,
};

pub mod verify_cli;
pub mod verify_cli_part2;

#[path = "../../../../tests/common/scratch.rs"]
pub mod case_scratch;

#[path = "../../../../tests/common/oracle.rs"]
pub mod oracle;
#[path = "../../../../tests/common/proc.rs"]
pub mod proc;
