//! Probes of the review of WP-800.
use super::wp438_judge::run_with_standard;
use super::*;

/// A block-scope declaration of a function that nothing else declares. On main
/// too the run ends with `internal error: … reported movers, … covered`.
#[test]
fn zz_a_block_scope_declaration_does_not_stop_the_run() {
    let main = "namespace legacy { inline int f() { int g(); return 1; } }
int main() { return legacy::f(); }
";
    let root = test_root("zz-wp800-block-scope");
    run_with_standard(&root, "", main, "", &[], &[], "c++17");
}
