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

#[test]
fn wp501_hidden_friend_beside_a_qualified_member_definition() {
    for (member, call) in [("", ""), ("void legacy::A::m() {}", "a.m();")] {
        let root = test_root("wp501-hidden-friend");
        let s = run_with_options(
            &root,
            "10",
            &format!(
                "#include \"s.h\"\n{member}\nint main() {{ legacy::A a; {call} return hidden(a) - 2; }}\n"
            ),
            "",
            &[(
                "s.h",
                "namespace legacy { struct A { friend int hidden(A) { return 2; } void m(); }; }\n",
            )],
            &["--site-ladders"],
        );
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("+namespace acme { struct A { friend int hidden(A)"), "{patch}");
        let census = s.get("stayer_census").unwrap();
        assert_eq!(get_u64(census, "movers"), Some(2), "{census:?}");
        assert_eq!(get_u64(census, "stayers"), Some(0));
        assert!(rows(report(&s), "moved_without_span").is_empty(), "{:?}", report(&s));
    }
}

#[test]
fn wp501_rung_zero_names_the_refutation_of_the_opening() {
    // The identifier is poisoned in only one command. The judge must
    // undo that opening's write while the other command still moves.
    let root = test_root("wp501-rung-zero");
    let source = "#pragma GCC poison acme\nnamespace legacy { int x; }\n";
    let s = run_with_options(
        &root,
        "5",
        source,
        "",
        &[("b.cpp", "namespace legacy { int spare; }\n")],
        &["--site-ladders"],
    );
    let census = s.get("stayer_census").unwrap();
    let [row] = rows(census, "rows") else { panic!("{census:?}") };
    assert_eq!(get_u64(census, "movers"), Some(1));
    assert_eq!(get_u64(census.get("by_rule").unwrap(), "-:rung_zero"), Some(1));
    assert_eq!(get_str(row, "name"), Some("legacy::x"));
    assert_eq!(get_str(row, "rule"), Some("-:rung_zero"));
    let id = row.get("finding_id").unwrap();
    let round = rows(&s, "rounds").iter().find(|r| r.get("round") == id.get("round")).unwrap();
    let ladder = round.get("site_ladders").unwrap();
    let index = |key| usize::try_from(get_u64(id, key).unwrap()).unwrap();
    let site = &rows(ladder, "sites")[index("site")];
    assert!(get_str(site, "path").unwrap().ends_with("/m.cpp"));
    assert_eq!(get_u64(site, "lo"), Some(source.find("legacy").unwrap() as u64));
    assert_eq!(get_u64(site, "rung"), Some(0));
    let finding = &rows(site, "refutations")[index("refutation")];
    assert_eq!(get_u64(finding, "rung"), Some(1));
    assert_eq!(get_str(finding, "reason"), Some("diagnostic"));
    assert_eq!(finding.get("verify_round"), rows(ladder, "blame")[0].get("verify_round"));
}
