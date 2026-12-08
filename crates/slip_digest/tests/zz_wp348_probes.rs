//! Review probes for WP-348 (Kiln WP-4785's widened deferred call
//! spelling bit): deferred calls whose spelling differs still differ, and
//! identical deferred calls still compare equal.

mod common;

use common::pairs;

fn dir(name: &str) -> std::path::PathBuf {
    common::manifest().join("tests/zz_wp348").join(name)
}

#[test]
fn zz_wp348_paren_deferred_call_differs() {
    pairs::differ(&dir("paren-deferred")).unwrap();
}

#[test]
fn zz_wp348_qualified_signature_call_differs() {
    pairs::differ(&dir("qualified-signature")).unwrap();
}

#[test]
fn zz_wp348_same_deferred_calls_are_equal() {
    pairs::equal(&dir("equal-deferred-reorder")).unwrap();
}
