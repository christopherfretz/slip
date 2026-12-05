//! The archived disk cases use the Slip executable Cargo built for this target.

#[path = "../../slip_refactor/tests/common/mod.rs"]
mod common;
#[path = "../../slip_refactor/tests/relocate_wraps/disk.rs"]
mod disk;
#[path = "../../../tests/common/scratch.rs"]
mod scratch;
#[path = "../../../tests/common/wraps_driver.rs"]
mod wraps_driver;
