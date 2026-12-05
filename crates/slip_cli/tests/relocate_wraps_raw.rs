//! WP-297 characterization of review-a through review-e inputs absent from
//! the archived WP-194 fixtures. Cargo builds the `slip` that verifies them.

mod common {
    #![allow(
        dead_code,
        reason = "the shared migration and verify drivers expose extra entry points"
    )]

    pub use crate::cli_common::work_root;

    #[path = "../../../slip_refactor/tests/common/migrate_driver.rs"]
    pub mod migrate_driver;
    #[path = "../../../slip_refactor/tests/common/verify_cli.rs"]
    pub mod verify_cli;
}

#[path = "../../slip_refactor/tests/relocate_wraps/raw.rs"]
mod cases;
#[path = "common/mod.rs"]
mod cli_common;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;
#[path = "../../../tests/common/wraps_driver.rs"]
mod wraps_driver;
