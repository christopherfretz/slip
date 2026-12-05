//! Re-check 2 of WP-283 (S6 totality): spellings that switch the process
//! rule off, or reach `std::process::Command::new` from `tests/common/`
//! outside the census, without `cargo xtask lint` or Clippy objecting.
#![allow(renamed_and_removed_lints)]

#[path = "../../../tests/common/zz_review283r2_alias.rs"]
mod zz_alias;

/// The lint's attribute rule looks for `disallowed_methods`; Clippy still
/// honours the lint's old name `disallowed_method` (renamed), and the
/// rename warning is allowed at the crate root above.
#[test]
#[allow(clippy::disallowed_method)]
fn zz_review283r2_renamed_lint_name_runs_the_oracle_unshaped() {
    let out = std::process::Command::new("clang++-19").arg("--version").output();
    assert!(out.is_ok_and(|o| o.status.success()));
}

/// A `tests/common/` file may carry an allow (the attribute rule covers only
/// `crates/*/tests/`) and, through an alias, is not counted by the census.
#[test]
fn zz_review283r2_common_alias_runs_the_oracle_unshaped() {
    let out = zz_alias::compiler("clang++-19").arg("--version").output();
    assert!(out.is_ok_and(|o| o.status.success()));
}
