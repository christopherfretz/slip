//! WP-277 E1 (`SLIP_E1`), a probe switch off by default that implies forced
//! proposals. One plan by physical closure: no S4 rule, no kind 35 tie, no
//! pin a reference site's refusal offers. A reference site the planner
//! declines keeps its bytes (rung 0) and pins nothing; a written site the
//! judge refutes steps to rung 0 and pins nothing; a site refuted at rung 0
//! pins its subject. At most three judge rounds (`SLIP_E1_JUDGE_ROUNDS`
//! lowers the cap). The summary's `forced.e1` object, and each round's,
//! counts the moved shares per entity and per written declaration, the
//! rung-0 sites by decline class, and the pins by class.
use super::wp277_forced::{
    ADL_HOLD, HarnessRun, forced, harness_run, harness_run_rebuilt, nested_files, pinned, run_tu,
};
use super::*;

/// The switch: one plan, its judge rounds.
const E1: &[(&str, &str)] = &[("SLIP_E1", "1")];

/// The switch, and no judge round's repair: the one plan's image.
const E1_PLAN: &[(&str, &str)] = &[("SLIP_E1", "1"), ("SLIP_FORCE_REPIN_ROUNDS", "0")];

/// The run's `forced.e1` object.
fn e1(summary: &Value) -> &Value {
    get_field(forced(summary), "e1").unwrap_or_else(|| panic!("no `forced.e1`: {summary:?}"))
}

fn e1_u64(summary: &Value, map: &str, key: &str) -> Option<u64> {
    get_u64(get_field(e1(summary), map)?, key)
}

/// The last round's stay set by each entry's first rule
/// (`stay_seeds_by_rule`), with their counts.
fn by_rule(summary: &Value) -> Vec<(String, u64)> {
    let last = rounds_of(summary).last().unwrap();
    match get_field(last, "stay_seeds_by_rule") {
        Some(Value::Object(rules)) => {
            rules.iter().map(|(rule, n)| (rule.clone(), n.as_u64().unwrap_or(0))).collect()
        }
        other => panic!("no `stay_seeds_by_rule`: {other:?}"),
    }
}

/// The run's sites of `class` that ended at their original bytes:
/// `[accepted, refuted_pinned, refuted_unpinned, rejected_unattributed,
/// unjudged]`.
fn ended(summary: &Value, class: &str) -> [u64; 5] {
    let row = get_field(e1(summary), "original_bytes").and_then(|m| get_field(m, class));
    let slot = |name| row.and_then(|r| get_u64(r, name)).unwrap_or(0);
    [
        slot("accepted"),
        slot("refuted_pinned"),
        slot("refuted_unpinned"),
        slot("rejected_unattributed"),
        slot("unjudged"),
    ]
}

/// Every round's refutations of sites at rung 0, with their evidence.
fn evidence(summary: &Value) -> Vec<&Value> {
    rounds_of(summary)
        .iter()
        .filter_map(|r| get_field(get_field(r, "forced")?, "e1"))
        .filter_map(|e| get_field(e, "rung0_refutations")?.as_array())
        .flatten()
        .collect()
}

/// Off by default: the same shapes report no `forced` object (the
/// switch-off tests of `wp277_forced` hold the rest).
#[test]
fn wp277_e1_switch_off_reports_nothing() {
    let files = [("h.h", ADL_HOLD), ("a.cpp", "#include \"h.h\"\nint f() { return 0; }\n")];
    let (summary, _) = run_tu("wp277-e1-off", &files, "", &[]);
    assert!(get_field(&summary, "forced").is_none(), "{summary:?}");
}

/// (a) The stay set by physical closure: the staying alias's dependent call
/// finds `adl_begin` by ordinary lookup (a kind 35 row, the `S6` tie
/// without the switch), and nothing ties it under E1: `adl_begin` moves in
/// the one plan, its hold is a fold check the judges decide, and no `S4`
/// or `S6` stayer is seeded. Census: three owned units (`adl_begin` and
/// `other` move, the alias stays), each its own written declaration.
#[test]
fn wp277_e1_a_lookup_hold_does_not_make_its_entity_stay() {
    let source = "#include \"h.h\"\nint use() { int x = 1; \
                  legacy::detail::IterOfRange<int> p = legacy::adl_begin(x); \
                  return *p + legacy::other(); }\n";
    let files = [("h.h", ADL_HOLD), ("a.cpp", source)];
    let policy = "stay legacy::detail::IterOfRange\n";
    let (summary, patch) = run_tu("wp277-e1-hold", &files, policy, E1_PLAN);
    assert_eq!(get_str(&summary, "stop_reason"), Some("forced_unverified"), "{summary:?}");
    assert!(patch.contains("acme::adl_begin(x)"), "{patch}");
    let census = get_field(&summary, "stayer_census").unwrap();
    assert_eq!(get_u64(census, "movers"), Some(2), "{census:?}");
    let rules = by_rule(&summary);
    assert!(rules.iter().all(|(r, _)| r != "S4" && r != "S6"), "{rules:?}");
    assert!(rules.iter().any(|(r, _)| r == "S3"), "{rules:?}");
    let fold = get_field(forced(&summary), "fold").unwrap();
    assert_eq!(get_u64(fold, "adl_hold:ordinary_lookup"), Some(1), "{fold:?}");

    let moved = get_field(e1(&summary), "moved_pct").unwrap();
    assert_eq!(get_str(moved, "entities"), Some("66.67"), "{moved:?}");
    assert_eq!(get_u64(moved, "entities_moved"), Some(2), "{moved:?}");
    assert_eq!(get_u64(moved, "entities_stayed"), Some(1), "{moved:?}");
    assert_eq!(get_u64(moved, "written_decls_moved"), Some(2), "{moved:?}");
    assert_eq!(get_u64(moved, "written_decls_stayed"), Some(1), "{moved:?}");
    assert_eq!(get_u64(moved, "written_decls_split"), Some(0), "{moved:?}");
    assert_eq!(get_str(moved, "written_decls"), Some("66.67"), "{moved:?}");
}

/// (a) No `S4`: `use` finds `touch` only by argument-dependent lookup on
/// the staying `T` (a kind 7 hold). Without the switch the hold keeps
/// `touch` on the old side (`S4`); under E1 nothing seeds it, so it moves
/// in the plan and the stay set has no `S4` entry.
#[test]
fn wp277_e1_an_adl_hold_does_not_make_its_function_stay() {
    let files = [
        (
            "h.h",
            "#pragma once\nnamespace legacy {\nstruct T {};\n\
             inline int touch(T) { return 1; }\n}\n",
        ),
        ("a.cpp", "#include \"h.h\"\nint use() { legacy::T t; return touch(t); }\n"),
    ];
    let policy = "stay legacy::T\n";
    let (off, _) = run_tu("wp277-e1-adl-off", &files, policy, &[]);
    assert!(by_rule(&off).iter().any(|(r, _)| r == "S4"), "{:?}", by_rule(&off));
    let (summary, patch) = run_tu("wp277-e1-adl", &files, policy, E1);
    eprintln!("wp277-e1-adl: {:?}\n{patch}", get_field(forced(&summary), "e1"));
    let rules = by_rule(&summary);
    assert!(rules.iter().all(|(r, _)| r != "S4"), "{rules:?}");
    let moved = get_field(&rounds_of(&summary)[0], "forced")
        .and_then(|f| get_field(f, "e1"))
        .and_then(|e| get_field(e, "moved_pct"))
        .unwrap();
    assert_eq!(get_u64(moved, "entities_moved"), Some(1), "{moved:?}");
}

/// The directive pair of `wp277_forced` (`wp277_forces_a_dvu_pair_...`):
/// `t.h` and `a.cpp` name `APInt` through `using namespace legacy;`, and
/// the planner declines both directives (`directive_visibility_unknown`).
const DVU: [(&str, &str); 4] = [
    (
        "h.h",
        "#pragma once\nnamespace legacy { struct APInt { int v; };\n\
         inline bool operator==(unsigned long, const APInt&) { return true; } }\n",
    ),
    (
        "t.h",
        "#pragma once\n#include \"h.h\"\nnamespace {\nusing namespace legacy;\n\
         inline bool f(APInt a) { return 1ul == a; }\n}\n",
    ),
    ("late.h", "#pragma once\nnamespace legacy { inline int stays() { return 2; } }\n"),
    (
        "a.cpp",
        "#include \"t.h\"\n#include \"late.h\"\nusing namespace legacy;\n\
         int user() { return f(APInt{1}) + stays(); }\n",
    ),
];

/// [`DVU`] under `env`, `late.h` read-only.
fn dvu_run(tag: &str, env: &[(&str, &str)]) -> HarnessRun {
    let run = harness_run(tag, &DVU, &["late.h"], &["a.cpp"], env);
    show(tag, &run);
    run
}

/// (c) The declined directives keep their bytes (rung 0) and pin nothing:
/// `APInt` moves in the one plan's image. The kept directive of `t.h`
/// names `legacy` where the image no longer declares it, so the judge
/// rejects the reader; its error falls on the directive's name, outside
/// the declined site (the directive's end, with no subject), so it blames
/// no site: with one judge round both end at their original bytes
/// rejected and unattributed, not accepted.
#[test]
fn wp277_e1_a_declined_site_keeps_its_bytes_without_a_pin() {
    let env = [E1[0], ("SLIP_E1_JUDGE_ROUNDS", "1")];
    let run = dvu_run("wp277-e1-declined", &env);
    let summary = &run.summary;
    assert_eq!(get_str(summary, "stop_reason"), Some("forced_unverified"), "{summary:?}");
    assert_eq!(pinned(summary, "directive_visibility_unknown"), None, "{summary:?}");
    assert_eq!(get_field(e1(summary), "rung0_pins"), Some(&Value::Object(Vec::new())));
    assert_eq!(ended(summary, "directive_visibility_unknown"), [0, 0, 0, 2, 0]);
    assert!(run.patch.contains("+namespace acme { struct APInt"), "{}", run.patch);
    assert!(!run.patch.contains("-using namespace legacy;"), "{}", run.patch);
}

/// (d) The same directives with the judge rounds: a refutation at rung 0
/// pins the site's subjects, and these sites have none, so nothing is
/// pinned; the unattributed reader is frozen (`S8`) and its units stay. The
/// run then stops on `pin_none` with a refused set, and publishes the last
/// image the gate judged (round 0's) as judged, recording the stop it
/// replaced.
#[test]
fn wp277_e1_a_pin_none_stop_publishes_the_last_judged_image() {
    let run = dvu_run("wp277-e1-frozen", E1);
    let summary = &run.summary;
    assert_eq!(get_str(summary, "stop_reason"), Some("forced_unverified"), "{summary:?}");
    let rounds = rounds_of(summary);
    let last = rounds.last().unwrap();
    assert_eq!(get_str(last, "stop_reason"), Some("pin_none"), "{last:?}");
    let replaced = get_field(e1(summary), "published_last_judged").unwrap();
    assert_eq!(get_str(replaced, "stop"), Some("pin_none"), "{:?}", e1(summary));
    let judged = get_u64(replaced, "round").unwrap();
    assert_eq!(get_u64(&rounds[0], "round"), Some(judged), "{:?}", e1(summary));
    assert!(get_str(summary, "overlay").is_some(), "{summary:?}");
    assert!(run.patch.contains("+namespace acme { struct APInt"), "{}", run.patch);
    assert!(by_rule(summary).iter().any(|(r, _)| r == "S8"), "{summary:?}");
    assert_eq!(get_field(e1(summary), "rung0_pins"), Some(&Value::Object(Vec::new())));
    assert!(evidence(summary).is_empty(), "{summary:?}");
    let first = get_field(get_field(&rounds[0], "forced").unwrap(), "e1").unwrap();
    let dvu =
        get_field(get_field(first, "original_bytes").unwrap(), "directive_visibility_unknown");
    assert_eq!(dvu.and_then(|d| get_u64(d, "rejected_unattributed")), Some(2), "{first:?}");
}

/// (c, d) A written site the judge refutes steps to rung 0 with no pin;
/// refuted again there, it pins its subject. The nested `ArrayRef` site of
/// `wp277_forced` (forced past `contested`) is written, refuted, kept, and
/// refuted at rung 0: its subject is pinned, `Other` moves, and the final
/// image verifies within the three judge rounds. The site is counted under
/// `refuted` (a written edit the judge refuted), refuted and pinned.
#[test]
fn wp277_e1_a_refuted_written_site_steps_to_rung_0_then_pins() {
    let files = nested_files();
    let tag = "wp277-e1-nested";
    let run = harness_run(tag, &files, &["aref.h"], &["a.cpp", "b.cpp", "c.cpp"], E1);
    let summary = &run.summary;
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let used = get_u64(e1(summary), "judge_rounds_used").unwrap();
    assert!((2..=3).contains(&used), "{:?}", e1(summary));
    assert_eq!(get_u64(e1(summary), "judge_round_cap"), Some(3));
    assert!(get_u64(e1(summary), "refuted_to_rung0").is_some_and(|n| n >= 1), "{summary:?}");
    assert_eq!(e1_u64(summary, "rung0_pins", "refuted"), Some(1), "{:?}", e1(summary));
    assert_eq!(ended(summary, "refuted"), [0, 1, 0, 0, 0], "{:?}", e1(summary));
    // The evidence: the refuted site, what blamed it, the reader's message,
    // and the subject the refutation pinned.
    let rows: Vec<&Value> =
        evidence(summary).into_iter().filter(|r| get_str(r, "class") == Some("refuted")).collect();
    let pinned_rows: Vec<&&Value> = rows
        .iter()
        .filter(|r| get_field(r, "pinned").and_then(Value::as_array).is_some_and(|p| p.len() == 1))
        .collect();
    assert_eq!(pinned_rows.len(), 1, "{rows:?}");
    let row = pinned_rows[0];
    assert_eq!(get_field(row, "applied"), Some(&Value::Bool(true)), "{row:?}");
    assert!(get_field(row, "by").and_then(|b| get_str(b, "by")).is_some(), "{row:?}");
    assert!(get_str(row, "path").is_some_and(|p| p.ends_with("tiny.h")), "{row:?}");
    assert!(run.patch.contains("+  acme::Other o;"), "{}", run.patch);
    run.assert_final_verified(tag);
}

/// (d) The judge-round cap: with one judge round allowed, the first
/// rejected image is published as judged (`forced_unverified`), its
/// refutations unrepaired.
#[test]
fn wp277_e1_the_judge_round_cap_publishes_the_last_judged_image() {
    let files = nested_files();
    let env = [E1[0], ("SLIP_E1_JUDGE_ROUNDS", "1")];
    let run = harness_run("wp277-e1-cap", &files, &["aref.h"], &["a.cpp", "b.cpp", "c.cpp"], &env);
    let summary = &run.summary;
    assert_eq!(get_str(summary, "stop_reason"), Some("forced_unverified"), "{summary:?}");
    assert_eq!(get_u64(e1(summary), "judge_rounds_used"), Some(1), "{:?}", e1(summary));
    assert_eq!(get_u64(e1(summary), "judge_round_cap"), Some(1), "{:?}", e1(summary));
    assert_eq!(get_u64(e1(summary), "refuted_to_rung0"), Some(0), "{:?}", e1(summary));
}

/// Whether `patch` edits the file `name`.
fn touches(patch: &str, name: &str) -> bool {
    patch.lines().any(|l| l.starts_with("+++ ") && l.trim_end().ends_with(name))
}

/// Prints what a closure fixture's run made of its stay set, so a failing
/// assertion shows the whole outcome.
fn show(tag: &str, run: &HarnessRun) {
    eprintln!("{tag}: stop {:?}", get_str(&run.summary, "stop_reason"));
    eprintln!("{tag}: rules {:?}", by_rule(&run.summary));
    eprintln!("{tag}: census {:?}", get_field(&run.summary, "stayer_census"));
    eprintln!("{tag}: e1 {:?}", get_field(forced(&run.summary), "e1"));
    eprintln!("{tag}: patch\n{}", run.patch);
}

/// A generated header (`--rebuilt`) opens the nested namespace an owned
/// header opens too, as the generated `Intrinsics<Target>.h` headers open
/// `Intrinsic` beside `Intrinsics.h`. The generated opening is a seed
/// (`S1g`): its enumeration stays whole on the old side, while the owned
/// header's members of the same namespace move by closure; the use names
/// each where it is, and the image verifies.
#[test]
fn wp277_e1_a_generated_opening_stays_and_its_namespace_splits() {
    let tag = "wp277-e1-generated";
    let files = [
        (
            "gen.h",
            "#pragma once\nnamespace legacy {\nnamespace Intrinsic {\n\
             enum XIntrinsics : unsigned { x_foo = 1 };\n}\n}\n",
        ),
        (
            "intr.h",
            "#pragma once\n#include \"gen.h\"\nnamespace legacy {\nnamespace Intrinsic {\n\
             typedef unsigned ID;\ninline unsigned getId(ID i) { return i; }\n}\n}\n",
        ),
        (
            "a.cpp",
            "#include \"intr.h\"\nnamespace legacy {\n\
             unsigned use() { return Intrinsic::getId(Intrinsic::x_foo); }\n}\n",
        ),
    ];
    let run = harness_run_rebuilt(tag, &files, &["gen.h"], &["a.cpp"], E1);
    show(tag, &run);
    let summary = &run.summary;
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(by_rule(summary).iter().any(|(r, _)| r == "S1g"), "{summary:?}");
    assert!(!touches(&run.patch, "gen.h"), "{}", run.patch);
    assert!(run.patch.contains("+namespace acme {"), "{}", run.patch);
    run.assert_final_verified(tag);
}

/// A macro-written opening (`YAML_IS`, as `LLVM_YAML_IS_*` opens `yaml`)
/// holding a specialization: the opening's own refusal (`macro_body`, a
/// unit's, which keeps its pins under E1) pins the specialization, and the
/// primary stays with it (S7). The namespace's other member moves.
#[test]
fn wp277_e1_a_macro_written_opening_keeps_its_members() {
    let tag = "wp277-e1-macro-spec";
    let files = [
        (
            "yaml.h",
            "#pragma once\nnamespace legacy {\nnamespace yaml {\n\
             template <class T> struct Traits;\ninline int plain() { return 1; }\n}\n}\n\
             #define YAML_IS(T) namespace legacy { namespace yaml { \\\n\
             template <> struct Traits<T> { static int v() { return 2; } }; } }\n",
        ),
        (
            "a.cpp",
            "#include \"yaml.h\"\nstruct S {};\nYAML_IS(S)\n\
             int use() { return legacy::yaml::Traits<S>::v() + legacy::yaml::plain(); }\n",
        ),
    ];
    let run = harness_run(tag, &files, &[], &["a.cpp"], E1);
    show(tag, &run);
    let summary = &run.summary;
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(e1_u64(summary, "unit_refusal_pins", "macro_body"), Some(1), "{:?}", e1(summary));
    assert_eq!(pinned(summary, "macro_body"), Some(1), "{summary:?}");
    let rules = by_rule(summary);
    assert_eq!(rules, vec![("S6".to_owned(), 1), ("S7".to_owned(), 1)]);
    assert!(!run.patch.contains("-#define YAML_IS"), "{}", run.patch);
    assert!(run.patch.contains("legacy::yaml::Traits<S>::v() + acme::yaml::plain()"));
    assert!(
        run.patch
            .contains("namespace legacy { namespace yaml { template <class T> struct Traits; }}")
    );
    run.assert_final_verified(tag);
}

/// A namespace every definition of which a macro opens
/// (`DEMANGLE_NAMESPACE_BEGIN`), with one forward declaration in an
/// ordinary opening elsewhere (as at `MicrosoftDemangleNodes.h`): the owned
/// macro header is cut after the macro's opening (closed, and reopened
/// under the new name), so the class and its function move whole, and the
/// forward declaration's opening is renamed with them: no split.
#[test]
fn wp277_e1_a_macro_opened_namespace_moves_whole_with_its_forward_declaration() {
    let tag = "wp277-e1-macro-fwd";
    let files = [
        (
            "dem.h",
            "#pragma once\n#define DEM_BEGIN namespace legacy { namespace dem {\n\
             #define DEM_END } }\nDEM_BEGIN\nclass OutputBuffer { public: int n = 0; };\n\
             inline int size(const OutputBuffer &b) { return b.n; }\nDEM_END\n",
        ),
        (
            "fwd.h",
            "#pragma once\nnamespace legacy {\nnamespace dem {\nclass OutputBuffer;\n}\n}\n\
             int peek(legacy::dem::OutputBuffer *b);\n",
        ),
        (
            "a.cpp",
            "#include \"fwd.h\"\n#include \"dem.h\"\n\
             namespace legacy {\ninline int moves() { return 1; }\n}\n\
             int peek(legacy::dem::OutputBuffer *b) {\n\
             return legacy::dem::size(*b) + legacy::moves();\n}\n",
        ),
    ];
    let run = harness_run(tag, &files, &[], &["a.cpp"], E1);
    show(tag, &run);
    let summary = &run.summary;
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let moved = get_field(e1(summary), "moved_pct").unwrap();
    assert_eq!(get_u64(moved, "entities_moved"), Some(3), "{moved:?}");
    assert_eq!(get_u64(moved, "entities_stayed"), Some(0), "{moved:?}");
    assert_eq!(get_u64(moved, "written_decls_split"), Some(0), "{moved:?}");
    assert!(run.patch.contains("+}} namespace acme { namespace dem { class OutputBuffer"));
    assert!(run.patch.contains("+int peek(acme::dem::OutputBuffer *b);"), "{}", run.patch);
    run.assert_final_verified(tag);
}

/// The linkage split of `ABIBreak.cpp`: a generated header declares the
/// variable and takes its address under the old name; the owned source
/// defines it. The variable is held on the old side by a rule, not by
/// chance: the seed of the generated opening (`S1g`, `rebuilt_opening`)
/// holds both of the header's entities, and the definition, the same
/// unit, stays with them. The source's other function moves.
#[test]
fn wp277_e1_a_generated_extern_declaration_holds_its_definition() {
    let tag = "wp277-e1-linkage";
    let files = [
        (
            "abi.h",
            "#pragma once\nnamespace legacy {\nextern int DisableChecks;\n\
             __attribute__((weak)) int *VerifyDisable = &DisableChecks;\n}\n",
        ),
        (
            "abi.cpp",
            "#include \"abi.h\"\nnamespace legacy {\nint DisableChecks = 1;\n}\n\
             namespace legacy {\nint moves() { return DisableChecks; }\n}\n",
        ),
    ];
    let run = harness_run_rebuilt(tag, &files, &["abi.h"], &["abi.cpp"], E1);
    show(tag, &run);
    let summary = &run.summary;
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert!(!run.patch.contains("-int DisableChecks"), "{}", run.patch);
    assert!(run.patch.contains("+namespace acme {"), "{}", run.patch);
    assert_eq!(by_rule(summary), vec![("S1g".to_owned(), 2)]);
    run.assert_final_verified(tag);
}
