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
        let key = fx.pre_key(&c, "legacy::detail::take");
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
        // The concrete reader accepts the body-originated stringized literal
        // under the existing G-str rule.
        assert_eq!(sc.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
        if literal {
            // The template reader still mismatches on the changed stringized
            // literal for two distinct reasons: (1) the instantiation's
            // admitted `SiteKind::String` site fails `claim_holds` because the
            // paired dependent spelling check gives no evidence to G-str
            // (waiting on Kiln's stringized-holders record, consumed by
            // WP-526), and (2) the template pattern's enclosing call is
            // type-dependent with no `ArrayToPointerDecay`, so G-str
            // Condition 1 leaves the literal strict and step 2r refuses before
            // `SiteKind::String` (waiting on separate Slip G-str pattern
            // admissibility work).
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
    let key = fx.pre_key(&o, "legacy::take");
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

// F4 (O7): a failed uninstantiated dependent spelling must NOT record a
// `never_instantiated` entry in the shard or report.
#[test]
fn wp536_failed_uninstantiated_spelling_records_no_never_instantiated() {
    let (shard, report) = compare(
        "wp536-fail-uninst",
        "",
        "acme::take",
        vec![("int take(long);", 0, lit("int take(long); int take(char);"))],
    );
    failed(&shard, "definition");
    assert!(
        !shard.counters.iter().any(|c| c.name.starts_with("verify.spelling.never_instantiated.")),
        "failed uninstantiated spelling must not record never_instantiated counter: {:?}",
        shard.counters
    );
    assert!(!report.to_text().contains("never_instantiated"));
}

// F3 (M-O8): changing the written role of a dependent reference across the
// edit (Expr vs UsingDecl) while keeping the same definition-time found set
// must fail with `"different written role"`.
#[test]
fn wp536_different_written_role_across_edit_fails() {
    let source = "namespace legacy { template<class U> int take(U); template<class U> int take(U*); }\n\
                  template<class T> struct Box { static int run(T x) { return legacy::take(x); } };\n";
    let fx = Fx::new("wp536-role", &[("a.cpp", source)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key = fx.pre_key(&o, "legacy::take");
    let (ov, id) = fx.build_overlay(
        &[(
            "a.cpp",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("static int run(T x) { return ", 0, lit("friend int ")),
                ("legacy::take", 0, spelled(0, "acme::take")),
                ("(x); }", 0, lit("<T>(T);")),
            ],
        )],
        vec![key],
    );
    let (shard, _) = fx.verify_overlay(&o, id, &ov, ns_declared("acme", "legacy", vec![]));
    failed(&shard, "different written role");
}

// F3 (M-O3): an edit whose pre-image range starts inside a dependent name's
// own token (`ke` inside `take`, so `p.lo < edit.pre_lo` and
// `p.hi == edit.pre_hi`) must not treat the outer pre-image dependent ref as
// answering the inner edit.
#[test]
fn wp536_edit_starting_inside_dependent_name_does_not_match_pre_ref() {
    let source = "namespace legacy { int take(int); int take(long); int tast(int); int tast(long); }\n\
         template<class T> int use(T x) { return legacy::take(x); }\n";
    let fx = Fx::new("wp536-pre-lo", &[("a.cpp", source)]);
    let o = fx.observer("a.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key = fx.pre_key(&o, "legacy::take(int)");
    // Edit only the two-byte suffix `ke` (occ 2, after the two `take`
    // declarations) inside `legacy::take(x)` to `st`, forming `legacy::tast(x)`.
    // Both `take` and `tast` are dependent refs whose `d.name` spans start
    // before the edit (`p.lo < pre_lo` / `p.lo < post_lo`) and end at
    // `pre_hi` / `post_hi`. On post `p.lo >= post_lo` yields 0 answering refs
    // (`NotSeen`) and defers the paired check. On pre `p.lo >= pre_lo` also
    // yields 0 answering dependent refs (0 failed). Dropping `p.lo >= pre_lo`
    // (M-O3) matches the pre-image `take` and fails with
    // `"missing post-image dependent reference"`.
    let (ov, id) = fx.build_overlay(&[("a.cpp", vec![("ke", 2, spelled(0, "st"))])], vec![key]);
    let (shard, _) = fx.verify_overlay(&o, id, &ov, ns_declared("acme", "legacy", vec![]));
    let section = shard.spellings.as_ref().unwrap();
    assert!(
        section.failed.is_empty(),
        "inner edit starting inside dependent name must not match outer pre-image ref: {section:?}"
    );
}

type NestedRow = (String, VerdictKind, usize, usize, String, u64, Vec<String>);

fn nested_stringized(
    tag: &str,
    inner: &str,
    readers: &[(&str, &str)],
    extra_header_edits: Vec<(&str, usize, Vec<TestPiece>)>,
) -> Vec<NestedRow> {
    let header = format!(
        "namespace legacy::detail {{ template<class T> int take(T &) {{ return 1; }} }}\n\
         int check(const char*,int,int);\n\
         int checkn(unsigned long,int,int);\n\
         int checkw(const wchar_t*,int,int);\n\
         template<unsigned long N> int checkt(int a,int b) {{ return a + b + (int)N; }}\n\
         #define WIDE(s) L ## s\n\
         #define INNER(v, m) {inner}\n\
         #define OUTER(e, m) INNER(legacy::detail::take(e), m)\n"
    );
    let mut files = vec![("t.h", header.as_str())];
    files.extend(readers.iter().copied());
    let fx = Fx::new(tag, &files);
    let obs: Vec<_> =
        readers.iter().enumerate().map(|(i, (name, _))| fx.observer(name, &[], i as u64)).collect();
    let maps: Vec<_> = obs.iter().map(|o| fx.map_and_publish(o).1).collect();
    let key = fx.pre_key(&obs[0], "legacy::detail::take");
    let mut edits = vec![
        ("namespace legacy", 0, lit("namespace acme")),
        ("legacy::detail::take", 0, spelled(0, "acme::detail::take")),
    ];
    edits.extend(extra_header_edits);
    let (ov, id) = fx.build_overlay(&[("t.h", edits)], vec![key]);
    let decl = ns_declared("acme", "legacy", vec![]);
    let mut shards = Vec::new();
    let mut decl_id = None;
    for o in &obs {
        let (s, d) = fx.verify_overlay(o, id, &ov, decl.clone());
        decl_id = Some(d);
        shards.push(s);
    }
    let triples: Vec<_> =
        obs.iter().zip(&shards).zip(&maps).map(|((o, s), m)| (o, s, *m)).collect();
    let _report = fx.fold_overlay(id, &ov, &decl, decl_id.unwrap(), false, &triples);
    readers
        .iter()
        .zip(&shards)
        .map(|((name, _), s)| {
            let v = s.verdict.as_ref().unwrap();
            let (held, failed_cnt) = s.spellings.as_ref().map_or((0, 0), |sp| {
                (sp.held.iter().map(|h| h.count as usize).sum(), sp.failed.len())
            });
            let detail = format!(
                "reason={:?} total={} findings={:?} spellings={:?}",
                v.reason, v.total, v.findings, s.spellings
            );
            let names: Vec<String> = v
                .findings
                .iter()
                .map(|f| {
                    assert_eq!(f.kind, FindingKind::Changed, "{detail}");
                    f.name.clone()
                })
                .collect();
            ((*name).to_owned(), v.kind, held, failed_cnt, detail, v.total, names)
        })
        .collect()
}

const CONCRETE_READER: (&str, &str) =
    ("concrete.cpp", "#include \"t.h\"\nint run(int x){ return OUTER(x, 1); }\n");
const PATTERN_READER: (&str, &str) = (
    "pattern.cpp",
    "#include \"t.h\"\ntemplate<class T> int use(T x){ return OUTER(x, 1); }\ntemplate int use<int>(int);\n",
);

/// Step-1 two-reader verdicts:
/// - `concrete.cpp`: `Verified` (`total == 0`, spelling held `(1, 0)`).
/// - `pattern.cpp`: `Mismatch` with spelling held `(1, 0)` and `total == 2`
///   `Changed` findings on the stringized `StringLiteral`:
///   1. `template <class> int use(type-parameter-0-0)` (pattern): `check(#v,
///      legacy::detail::take(x), 1)` is type-dependent, so `#v` has no
///      `ArrayToPointerDecay` cast in the pattern AST (`can_decay == false`).
///      G-str Condition 1 (`eval_string_site`) returns `NotAdmitted`, leaving
///      the literal strict so step 2r refuses on `pre_u.relaxed !=
///      post_u.relaxed` before `SiteKind::String` (waits on separate Slip
///      G-str pattern-call admissibility work beyond Kiln's holders record).
///   2. `use<int>(int)` (instantiation): admitted as `SiteKind::String`
///      (`can_decay == true`), refused at `claim_holds` because WP-536 gives
///      no evidence to G-str (waits on Kiln's stringized-holders record,
///      consumed by WP-526).
#[test]
fn wp536_step1_shape_verdicts() {
    let rows = nested_stringized(
        "wp536-step1",
        "check(#v, v, m)",
        &[CONCRETE_READER, PATTERN_READER],
        vec![],
    );
    assert_eq!(rows[0].1, VerdictKind::Verified, "{}", rows[0].4);
    assert_eq!(rows[0].5, 0, "{}", rows[0].4);
    assert_eq!(rows[1].1, VerdictKind::Mismatch, "{}", rows[1].4);
    assert_eq!((rows[1].2, rows[1].3), (1, 0), "{}", rows[1].4);
    assert_eq!(rows[1].5, 2, "{}", rows[1].4);
    assert_eq!(
        rows[1].6,
        vec!["template <class> int use(type-parameter-0-0)".to_owned(), "use<int>(int)".to_owned(),],
        "{}",
        rows[1].4
    );
}

#[test]
fn wp536_literal_as_sizeof_value_concrete_is_refused() {
    let rows =
        nested_stringized("wp536-sizeof", "checkn(sizeof(#v), v, m)", &[CONCRETE_READER], vec![]);
    assert_ne!(rows[0].1, VerdictKind::Verified, "{}", rows[0].4);
}

#[test]
fn wp536_literal_as_template_argument_concrete_is_refused() {
    let rows =
        nested_stringized("wp536-targ", "checkt<sizeof(#v)>(v, m)", &[CONCRETE_READER], vec![]);
    assert_ne!(rows[0].1, VerdictKind::Verified, "{}", rows[0].4);
}

#[test]
fn wp536_literal_as_array_bound_concrete_is_refused() {
    let rows = nested_stringized(
        "wp536-bound",
        "checkn(sizeof(char[sizeof(#v)]), v, m)",
        &[CONCRETE_READER],
        vec![],
    );
    assert_ne!(rows[0].1, VerdictKind::Verified, "{}", rows[0].4);
}

#[test]
fn wp536_pasted_literal_concrete_is_refused() {
    let rows =
        nested_stringized("wp536-paste", "checkw(WIDE(#v), v, m)", &[CONCRETE_READER], vec![]);
    assert_ne!(rows[0].1, VerdictKind::Verified, "{}", rows[0].4);
}

#[test]
fn wp536_other_bytes_in_literal_concrete_is_refused() {
    let rows = nested_stringized(
        "wp536-other",
        "check(#v, v, m)",
        &[CONCRETE_READER],
        vec![("(e), m)", 0, lit("((e)), m)"))],
    );
    assert_ne!(rows[0].1, VerdictKind::Verified, "{}", rows[0].4);
}

#[test]
fn wp536_literal_as_sizeof_value_template_is_refused() {
    let rows =
        nested_stringized("wp536-sizeof-t", "checkn(sizeof(#v), v, m)", &[PATTERN_READER], vec![]);
    assert_ne!(rows[0].1, VerdictKind::Verified, "{}", rows[0].4);
}

#[test]
fn wp536_outer_level_stringized_argument_edited_at_invocation_verifies() {
    let header = "namespace legacy::detail { template<class T> int take(T &) { return 1; } }\n\
                  int check(const char*,int,int);\n\
                  #define OUTER(e, m) check(#e, e, m)\n";
    let reader = "#include \"t.h\"\nint run(int x){ return OUTER(legacy::detail::take(x), 1); }\n";
    let fx = Fx::new("wp536-outer-arg", &[("t.h", header), ("concrete.cpp", reader)]);
    let o = fx.observer("concrete.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key = fx.pre_key(&o, "legacy::detail::take");
    let (ov, id) = fx.build_overlay(
        &[
            ("t.h", vec![("namespace legacy", 0, lit("namespace acme"))]),
            ("concrete.cpp", vec![("legacy::detail::take", 0, spelled(0, "acme::detail::take"))]),
        ],
        vec![key],
    );
    let (shard, _) = fx.verify_overlay(&o, id, &ov, ns_declared("acme", "legacy", vec![]));
    assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Verified);
    let sp = shard.spellings.as_ref().unwrap();
    assert_eq!(sp.held.len(), 1, "{sp:?}");
    assert!(sp.failed.is_empty(), "{sp:?}");
}

#[test]
fn wp536_body_edit_resolving_another_entity_is_refused() {
    let header = "namespace legacy::detail { template<class T> int take(T &) { return 1; } }\n\
                  namespace other::detail { template<class T> int take(T &) { return 2; } }\n\
                  int check(const char*,int,int);\n\
                  #define INNER(v, m) check(#v, v, m)\n\
                  #define OUTER(e, m) INNER(legacy::detail::take(e), m)\n";
    let fx = Fx::new("wp536-other-entity", &[("t.h", header), CONCRETE_READER]);
    let o = fx.observer("concrete.cpp", &[], 0);
    fx.map_and_publish(&o);
    let key = fx.pre_key(&o, "legacy::detail::take");
    let (ov, id) = fx.build_overlay(
        &[(
            "t.h",
            vec![
                ("namespace legacy", 0, lit("namespace acme")),
                ("legacy::detail::take", 0, spelled(0, "other::detail::take")),
            ],
        )],
        vec![key],
    );
    let (shard, _) = fx.verify_overlay(&o, id, &ov, ns_declared("acme", "legacy", vec![]));
    assert_eq!(shard.verdict.as_ref().unwrap().kind, VerdictKind::Mismatch);
    let sp = shard.spellings.as_ref().unwrap();
    assert_eq!(sp.failed.len(), 1, "{sp:?}");
}
