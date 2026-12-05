//! Re-check 2 of WP-283 (S6 totality): switches of the process rule that
//! `oracle-spawn` does not see. Each is shown with a real Clippy run in
//! `.build/review-283/r2/` (fixture `clippyfx`, and the repo probe
//! `crates/slip_exec/tests/zz_review283r2_switches.rs`).
mod common;

use common::Fixture;

fn lint(f: &Fixture) -> Vec<String> {
    xtask::lint::run(f.root()).unwrap().iter().map(ToString::to_string).collect()
}

#[test]
fn zz_review283r2_workspace_lints_allow_the_rule() {
    let f = Fixture::new("zz-r2-workspace-lints");
    assert!(lint(&f).is_empty());
    let root = std::fs::read_to_string(f.path("Cargo.toml")).unwrap();
    f.write(
        "Cargo.toml",
        &format!("{root}\n[workspace.lints.clippy]\ndisallowed_methods = \"allow\"\n"),
    );
    assert!(
        lint(&f).iter().any(|v| v.contains("oracle-spawn")),
        "the root manifest switched the rule off unseen"
    );
}

#[test]
fn zz_review283r2_renamed_lint_name_allows_the_rule() {
    let f = Fixture::new("zz-r2-renamed");
    f.write(
        "crates/slip_kiln/tests/renamed.rs",
        "#![allow(renamed_and_removed_lints)]\n#[allow(clippy::disallowed_method)]\nfn f() {}\n",
    );
    assert!(
        lint(&f).iter().any(|v| v.contains("oracle-spawn")),
        "the rule's old name switched it off unseen"
    );
}

#[test]
fn zz_review283r2_common_alias_is_not_counted() {
    let f = Fixture::new("zz-r2-alias");
    f.write(
        "tests/common/launch.rs",
        "use std::process::Command as Launch;\n\
         #[allow(clippy::disallowed_methods)]\n\
         pub fn compiler(name: &str) -> Launch { Launch::new(name) }\n",
    );
    assert!(
        !lint(&f).is_empty(),
        "an aliased constructor with an allow in tests/common/ is neither counted nor refused"
    );
}
