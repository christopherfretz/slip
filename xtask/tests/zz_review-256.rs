//! Review 256 probes (not permanent tests).

use std::path::PathBuf;
use xtask::transform::slip_from_cargo_messages;

fn art(pkg: &str, name: &str, kind: &str, exe: &str, fresh: bool) -> String {
    format!(
        r#"{{"reason":"compiler-artifact","package_id":"path+file:///w/crates/{pkg}#0.1.0","manifest_path":"/w/crates/{pkg}/Cargo.toml","target":{{"kind":["{kind}"],"name":"{name}","src_path":"/w/src/main.rs"}},"profile":{{"test":false}},"executable":{exe},"fresh":{fresh}}}"#
    )
}
const DONE: &str = r#"{"reason":"build-finished","success":true}"#;

/// Two `slip` artifacts of the SAME package (cargo's shape for a multi-target
/// build, `build.target = [a, b]`): the map keyed by (package_id, name)
/// keeps the last; the uniqueness check never sees two.
#[test]
fn zz_review_256_same_package_two_slips_is_not_refused() {
    let a = art("slip_cli", "slip", "bin", r#""/t/x86_64-unknown-linux-gnu/debug/slip""#, true);
    let b = art("slip_cli", "slip", "bin", r#""/t/aarch64-unknown-linux-gnu/debug/slip""#, true);
    let got = slip_from_cargo_messages(&format!("{a}\n{b}\n{DONE}\n"));
    // Contract (spec/landed/harness/WP-256.md item 3): "more than one" is an error.
    assert_eq!(got, Ok(PathBuf::from("/t/aarch64-unknown-linux-gnu/debug/slip")), "{got:?}");
}

/// A `slip` example (kind `example`, with an executable) is not taken.
#[test]
fn zz_review_256_example_named_slip_is_not_taken() {
    let ex = art("slip_cli", "slip", "example", r#""/t/debug/examples/slip""#, false);
    let e = slip_from_cargo_messages(&format!("{ex}\n{DONE}\n")).unwrap_err();
    assert!(e.contains("no `slip`"), "{e}");
    let bin = art("slip_cli", "slip", "bin", r#""/t/debug/slip""#, false);
    assert_eq!(
        slip_from_cargo_messages(&format!("{ex}\n{bin}\n{DONE}\n")),
        Ok(PathBuf::from("/t/debug/slip"))
    );
}

/// `fresh: true` with an executable that does not exist is taken as is; the
/// run then fails each test with "cannot run" (fail closed downstream).
#[test]
fn zz_review_256_fresh_missing_executable_is_taken() {
    let s = art("slip_cli", "slip", "bin", r#""/nonexistent/zz/debug/slip""#, true);
    assert_eq!(
        slip_from_cargo_messages(&format!("{s}\n{DONE}\n")),
        Ok(PathBuf::from("/nonexistent/zz/debug/slip"))
    );
}
