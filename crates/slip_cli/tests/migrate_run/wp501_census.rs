//! A macro delivers an opening in a different file from the one edited.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

#[test]
fn wp501_macro_across_files_moves_and_counts_every_delivery() {
    let root = test_root("wp501-macro");
    let s = run_with_options(
        &root,
        "10",
        "#include \"defs.h\"\nDECL(Thing)\nnamespace legacy { int spare; }\n",
        "",
        &[("defs.h", "#define DECL(T) namespace legacy { struct T {}; }\n")],
        &["--site-ladders"],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+#define DECL(T) namespace acme"), "{patch}");
    let census = s.get("stayer_census").unwrap();
    assert_eq!(get_u64(census, "movers"), Some(2), "{census:?}");
    assert_eq!(get_u64(report(&s), "plan_movers"), Some(2));
    assert!(rows(census, "rows").is_empty());
    assert!(rows(report(&s), "moved_without_span").is_empty());
}

#[test]
fn wp501_macro_refutation_lists_the_pinned_delivery_by_key_and_name() {
    let root = test_root("wp501-macro-pin");
    let s = run_with_options(
        &root,
        "10",
        "#include \"defs.h\"\nnamespace acme { struct Thing {}; }\nDECL(Thing)\nnamespace legacy { int spare; }\n",
        "",
        &[("defs.h", "#define DECL(T) namespace legacy { struct T {}; }\n")],
        &["--site-ladders"],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains("+namespace acme { int spare; }") && !patch.contains("+#define"),
        "{patch}"
    );
    let census = s.get("stayer_census").unwrap();
    let [entry] = rows(census, "rows") else { panic!("{census:?}") };
    assert_eq!(get_str(entry, "name"), Some("legacy::Thing"), "{entry:?}");
    assert_eq!(get_str(entry, "rule"), Some("S6:pin"), "{census:?}");
    assert_eq!(get_u64(census.get("by_rule").unwrap(), "S6:pin"), Some(1));
    assert_eq!(get_u64(census, "unexplained"), Some(0));
    assert!(
        rows(report(&s), "pins").iter().any(|e| get_str(e, "key") == get_str(entry, "key")),
        "{:?}",
        rows(report(&s), "pins")
    );
}

#[test]
fn wp501_post_records_are_uncapped_and_tu_local() {
    let root = test_root("wp501-many");
    let mut src = String::from("namespace legacy {\n");
    for n in 0..128 {
        use std::fmt::Write as _;
        writeln!(src, "static int x{n};").unwrap();
    }
    src.push_str("}\n");
    let s = run_with_options(&root, "10", &src, "", &[("b.cpp", &src)], &["--site-ladders"]);
    let census = s.get("stayer_census").unwrap();
    assert_eq!(get_u64(census, "movers"), Some(256), "{census:?}");
    assert_eq!(get_u64(census, "stayers"), Some(0));
    assert_eq!(report(&s).get("placement_missing"), Some(&Value::Bool(false)));
}
