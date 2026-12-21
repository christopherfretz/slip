//! WP-536: map both images through the verify job. Check the per-reader
//! spelling independently of the digest verdict and of the G-str rule.
use super::*;

const USE_INT: &str = "template int use<int>(int);";
const USE_LONG: &str = "template int use<long>(long);";

fn compare(
    tag: &str,
    instantiations: &str,
    spelling: &str,
    extra: Vec<(&str, usize, Vec<TestPiece>)>,
) -> (Shard, Report) {
    let source = format!(
        "namespace legacy {{ int take(int); int take(long); }}\n\
         using namespace legacy;\n\
         template<class T> int use(T x) {{ return legacy::take(x); }}\n\
         {instantiations}\n"
    );
    let fx = Fx::new(tag, &[("a.cpp", &source)]);
    let observer = fx.observer("a.cpp", &[], 0);
    let (_, pre) = fx.map_and_publish(&observer);
    let mut edits = vec![
        ("namespace legacy", 0, lit("namespace acme")),
        ("namespace legacy", 1, lit("namespace acme")),
        ("legacy::take", 0, spelled(0, spelling)),
    ];
    edits.extend(extra);
    let key = fx.pre_key(&observer, "legacy::take(int)");
    let (ov, id) = fx.build_overlay(&[("a.cpp", edits)], vec![key]);
    let decl = ns_declared("acme", "legacy", vec![]);
    let (shard, decl_id) = fx.verify_overlay(&observer, id, &ov, decl.clone());
    let report = fx.fold_overlay(id, &ov, &decl, decl_id, false, &[(&observer, &shard, pre)]);
    (shard, report)
}

fn failed(shard: &Shard, why: &str) {
    let section = shard.spellings.as_ref().unwrap();
    assert_eq!(section.failed.len(), 1, "{section:?}");
    assert!(section.held.is_empty());
    assert_eq!(section.failed[0].index, 0);
    assert_eq!(section.failed[0].found, None);
    assert!(section.failed[0].name.contains(why), "{section:?}");
}

#[test]
fn wp536_same_lookup_and_calls_hold_in_either_instantiation_order() {
    let both = format!("{USE_INT}\n{USE_LONG}");
    let (shard, report) = compare(
        "wp536-both",
        &both,
        "acme::take",
        vec![(USE_INT, 0, lit(USE_LONG)), (USE_LONG, 0, lit(USE_INT))],
    );
    let section = shard.spellings.as_ref().unwrap();
    assert_eq!(section.held.len(), 1, "{section:?}");
    assert!(!report.to_text().contains("never_instantiated"));
}

#[test]
fn wp536_never_instantiated_site_is_listed() {
    let (shard, report) = compare("wp536-never", "", "acme::take", vec![]);
    let section = shard.spellings.as_ref().unwrap();
    assert_eq!(section.held.len(), 1, "{section:?}");
    assert!(report.to_text().contains("never_instantiated"));
    let json = report.to_json();
    let rows =
        json.get("spellings").unwrap().get("never_instantiated").unwrap().as_array().unwrap();
    assert_eq!(rows.len(), 1);
    let site = &rows[0];
    assert_eq!(site.get("observer").unwrap().as_str().unwrap(), shard.observer.to_string());
    assert_eq!(site.get("index").unwrap().as_u64(), Some(0));
    assert_eq!(site.get("patterns").unwrap().as_u64(), Some(1));
    assert!(site.get("file").unwrap().as_str().unwrap().ends_with("/a.cpp"));
    let start = site.get("lo").unwrap().as_u64().unwrap();
    assert_eq!(site.get("hi").unwrap().as_u64(), Some(start + 10));
}

#[test]
fn wp536_changed_definition_overload_even_when_the_call_is_unchanged() {
    let (shard, _) = compare(
        "wp536-set",
        USE_INT,
        "acme::take",
        vec![("int take(long);", 0, lit("int take(long); int take(char);"))],
    );
    failed(&shard, "definition");
}

#[test]
fn wp536_qualifier_removal_adds_pending_adl() {
    let (shard, _) = compare("wp536-adl", USE_INT, "take", vec![]);
    failed(&shard, "ADL");
}

#[test]
fn wp536_one_of_two_instantiations_changes_callee() {
    let both = format!("{USE_INT}\n{USE_LONG}");
    let (shard, _) =
        compare("wp536-callee", &both, "acme::take", vec![("(x)", 0, lit("(x + 0L)"))]);
    failed(&shard, "callee");
}

#[test]
fn wp536_missing_or_extra_instantiation_is_a_refutation() {
    let both = format!("{USE_INT}\n{USE_LONG}");
    for (tag, before, after) in [("drop", both.as_str(), USE_INT), ("add", USE_INT, &both)] {
        let (shard, _) = compare(tag, before, "acme::take", vec![(before, 0, lit(after))]);
        failed(&shard, "SpecRef");
    }
}

#[test]
fn wp536_shared_nested_body_preserves_both_readers_without_waiving_the_literal() {
    for literal in [false, true] {
        let value = if literal { "#v" } else { "\"\"" };
        let header = format!(
            "namespace legacy::detail {{ template<class T> int take(T &) {{ return 1; }} }}\n\
             int check(const char*,int,int);\n\
             #define INNER(v, m) check({value}, v, m)\n\
             #define OUTER(e, m) INNER(legacy::detail::take(e), m)\n"
        );
        let fx = Fx::new(
            "wp536-nested",
            &[
                ("t.h", &header),
                ("concrete.cpp", "#include \"t.h\"\nint run(int x){ return OUTER(x, 1); }\n"),
                (
                    "pattern.cpp",
                    "#include \"t.h\"\ntemplate<class T> int use(T x){ return OUTER(x, 1); }\ntemplate int use<int>(int);\n",
                ),
            ],
        );
        let c = fx.observer("concrete.cpp", &[], 0);
        let t = fx.observer("pattern.cpp", &[], 1);
        let (_, map_c) = fx.map_and_publish(&c);
        let (_, map_t) = fx.map_and_publish(&t);
        let key = Fx::parse_pre(&c, |unit, subject| {
            let end = u32::try_from(header.find("take(e)").unwrap() + 4).unwrap();
            let reference = slip_kiln::written::written_refs(unit)
                .into_iter()
                .find(|r| {
                    slip_kiln::ranges::file_range_or_why_in(&unit.tokens(), r.name)
                        .is_ok_and(|fr| fr.hi == end)
                })
                .unwrap();
            let origin = slip_kiln::written::origin(unit, reference.referent);
            with_input(unit, subject, |input| Keys::new(input).key_id(origin).unwrap()).unwrap()
        });
        let (ov, id) = fx.build_overlay(
            &[(
                "t.h",
                vec![
                    ("namespace legacy", 0, lit("namespace acme")),
                    ("legacy::detail::take", 0, spelled(0, "acme::detail::take")),
                ],
            )],
            vec![key],
        );
        let decl = ns_declared("acme", "legacy", vec![]);
        let (sc, decl_id) = fx.verify_overlay(&c, id, &ov, decl.clone());
        let (st, _) = fx.verify_overlay(&t, id, &ov, decl.clone());
        let report =
            fx.fold_overlay(id, &ov, &decl, decl_id, false, &[(&c, &sc, map_c), (&t, &st, map_t)]);
        for shard in [&sc, &st] {
            let section = shard.spellings.as_ref().unwrap();
            assert_eq!(section.held.len(), 1, "{section:?}");
            assert!(section.failed.is_empty());
        }
        assert!(report.spellings()[0].passed());
        if literal {
            assert_eq!(st.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
        } else {
            assert_eq!(st.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
        }
    }
}

#[test]
fn wp536_same_callee_does_not_supply_a_missing_instantiation() {
    let (shard, _) = compare(
        "wp536-instance",
        USE_INT,
        "acme::take",
        vec![(USE_INT, 0, lit("template int use<char>(char);"))],
    );
    failed(&shard, "SpecRef");
}

#[test]
fn wp536_no_lookup_on_either_side_is_not_a_recorded_empty_set() {
    let source = "namespace legacy { int take(int); }\n\
                  template<class T> int use(T x) { return T::take(x); }\n";
    let fx = Fx::new("wp536-none", &[("a.cpp", source)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key = fx.pre_key(&o, "legacy::take(int)");
    let (ov, id) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("T::take", 0, spelled(0, "T ::take")),
            ],
        )],
        vec![key],
    );
    let (shard, _) = fx.verify_overlay(&o, id, &ov, ns_declared("acme", "legacy", vec![]));
    failed(&shard, "missing definition-time");
}

#[test]
fn wp536_selected_specializations_of_one_primary_are_distinct() {
    let source = "namespace legacy { template<class U> int take(U); }\n\
                  template<class T> int use(T x) { return legacy::take(x); }\n\
                  template int use<int>(int);\n";
    let fx = Fx::new("wp536-primary", &[("a.cpp", source)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key = Fx::parse_pre(&o, |unit, subject| {
        let entry = slip_kiln::written::dependent_names(unit)[0].entry;
        let decl = unit.ast().written_refs.found_at_definition(entry).unwrap().decls[0].decl;
        with_input(unit, subject, |input| Keys::new(input).key_id(decl).unwrap()).unwrap()
    });
    let (ov, id) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::take", 0, spelled(0, "acme::take")),
                ("(x)", 0, lit("(x + 0L)")),
            ],
        )],
        vec![key],
    );
    let (shard, _) = fx.verify_overlay(&o, id, &ov, ns_declared("acme", "legacy", vec![]));
    failed(&shard, "callee");
}

#[test]
fn wp536_recorded_empty_lookup_with_pending_adl_is_evidence() {
    let source = "namespace legacy { int take(int); }\n\
                  template<class T> int use(T x) { return take(x); }\n";
    let fx = Fx::new("wp536-empty", &[("a.cpp", source)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key = fx.pre_key(&o, "legacy::take(int)");
    let (ov, id) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![("namespace legacy", 0, lit("namespace acme")), ("take", 1, spelled(0, " take"))],
        )],
        vec![key],
    );
    let (shard, _) = fx.verify_overlay(&o, id, &ov, ns_declared("acme", "legacy", vec![]));
    let section = shard.spellings.as_ref().unwrap();
    assert_eq!(section.held.len(), 1, "{section:?}");
}

#[test]
fn wp536_a_second_expansion_with_a_different_direct_referent_still_vetoes() {
    let source = "namespace legacy { int take(int); int take(long); }\n\
                  #define GO(x) legacy::take(x)\n\
                  template<class T> int use(T x) { return GO(x); }\n\
                  template int use<int>(int);\n\
                  int concrete() { return GO(0L); }\n";
    let fx = Fx::new("wp536-veto", &[("a.cpp", source)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key = fx.pre_key(&o, "legacy::take(int)");
    let other = fx.pre_key(&o, "legacy::take(long)");
    let (ov, id) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::take", 0, spelled(0, "acme::take")),
            ],
        )],
        vec![key],
    );
    let (shard, _) = fx.verify_overlay(&o, id, &ov, ns_declared("acme", "legacy", vec![]));
    let section = shard.spellings.as_ref().unwrap();
    assert_eq!(section.failed.len(), 1, "{section:?}");
    assert_eq!(section.failed[0].found, Some(other));
}

#[test]
fn wp536_an_unseen_post_name_cannot_erase_a_pre_image_pattern() {
    // A functional cast has no callee written reference. The observer
    // still read a dependent call before the edit.
    let (shard, _) = compare("wp536-cast", "", "int", vec![]);
    failed(&shard, "missing post-image dependent reference");
}
