//! WP-297 characterization of review-a through review-e inputs absent from
//! the archived WP-194 fixtures. Cargo builds the `slip` that verifies them.

#[path = "../../slip_refactor/tests/relocate_wraps/raw.rs"]
mod cases;
#[path = "../../slip_refactor/tests/common/mod.rs"]
mod common;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;
#[path = "../../../tests/common/wraps_driver.rs"]
mod wraps_driver;
