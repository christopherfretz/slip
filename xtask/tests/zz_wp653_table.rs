//! The opt-level exceptions of the gate: the table and how a row is matched.

use xtask::test_runner::{self, OPT_LEVEL_EXCEPTIONS, PackageMeta, WorkspaceMeta};

fn verify(krate: &str, target: &str, kind: &str, opt_level: &str) -> Result<(), String> {
    let id = format!("path+file:///workspace/slip/crates/{krate}#0.0.0");
    let manifest_path = format!("/workspace/slip/crates/{krate}/Cargo.toml");
    let stream = format!(
        r#"{{"reason":"compiler-artifact","package_id":"{id}","manifest_path":"{manifest_path}","target":{{"kind":["{kind}"],"name":"{target}"}},"profile":{{"test":false,"debug_assertions":true,"overflow_checks":true,"opt_level":{opt_level}}},"executable":null}}"#
    );
    let mut meta = WorkspaceMeta::default();
    meta.packages.insert(
        id.clone(),
        PackageMeta { id, name: krate.to_owned(), manifest_path: manifest_path.into() },
    );
    test_runner::parse_cargo_messages(&stream).unwrap().verify_gate_profiles(&meta)
}

/// A new row fails here, so it cannot arrive with only its profile line.
#[test]
fn zz_wp653_the_table_has_one_row() {
    let rows: Vec<_> = OPT_LEVEL_EXCEPTIONS.iter().map(|r| (r.krate, r.opt_level)).collect();
    assert_eq!(rows, [("slip_model", "3")], "spec/harness.md §2 names every row and its cost");
}

/// The row is of the package, not of a target's name.
#[test]
fn zz_wp653_a_row_matches_the_package_only() {
    assert_eq!(verify("slip_model", "landings", "test", "\"3\""), Ok(()));
    let error = verify("slip_diff", "slip_model", "test", "\"3\"").unwrap_err();
    assert!(error.contains("Required: opt_level=0."), "{error}");
}

/// Cargo reports the level as text; a number is not that report.
#[test]
fn zz_wp653_a_level_reported_as_a_number_is_refused() {
    let error = verify("slip_model", "slip_model", "lib", "3").unwrap_err();
    assert!(error.contains("Required: opt_level=3 ("), "{error}");
}
