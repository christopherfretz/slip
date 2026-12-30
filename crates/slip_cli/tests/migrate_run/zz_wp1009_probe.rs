//! Probes of WP-1009. Both fail at e55b6907c.
use super::wp438_judge::run_text;
use super::*;

const H: &str = "#pragma once\nnamespace legacy {\ninline int one() { return 1; }\n}\n";
const B: &str = "#include \"h.h\"\nint b() { return legacy::one(); }\n";
const MAIN: &str = "#include \"h.h\"\nint main() { return legacy::one() - 1; }\n";
/// An owned file that no unit reads.
const LONE: &str = "namespace legacy { inline int lone() { return 0; } }\n";

fn go(root: &Path, files: &[(&str, &str)]) -> (i32, String) {
    let rounds = root.join("rounds").display().to_string();
    let options = ["--judged-control", "--closed-world", "--rounds-dir", &rounds, "-j", "2"];
    run_text(root, "40", MAIN, "", files, (&options, "c++20"), |_| {})
}

#[test]
fn zz_wp1009_the_log_says_why_a_closure_gap_run_failed() {
    let root = test_root("zz-wp1009-gap");
    let files = [("b.cpp", B), ("h.h", H), ("lone.inl", LONE)];
    let (code, said) = go(&root, &files);
    assert!(code == 2 && said.contains("closure_gap"), "{code} {said}");
    let log = fs::read_to_string(root.join("rounds/run.log")).unwrap();
    assert!(log.contains("closure_gap"), "{log}");
}

#[test]
fn zz_wp1009_a_run_that_does_not_get_the_store_leaves_the_log() {
    let root = test_root("zz-wp1009-busy");
    let files = [("b.cpp", B), ("h.h", H)];
    let (code, said) = go(&root, &files);
    assert_eq!(code, 0, "{said}");
    let log = fs::read(root.join("rounds/run.log")).unwrap();
    let held =
        slip_exec::store::Store::open(&root.join("store"), slip_exec::store::Access::Exclusive)
            .unwrap();
    let (code, said) = go(&root, &files);
    assert!(code == 3 && said.contains("busy"), "{code} {said}");
    drop(held);
    let after = fs::read(root.join("rounds/run.log")).unwrap();
    assert_eq!(String::from_utf8_lossy(&after), String::from_utf8_lossy(&log));
}
