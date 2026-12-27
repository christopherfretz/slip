//! WP-463. Real map, application and exact-overlay judge in a single sweep.
use super::built::same_value;
use super::wp438_judge::run_with_options;
use super::*;

// These cases need a pin at the qualified site to exercise the next map.
const PIN_OPTIONS: &[&str] = &["--site-ladders", "--no-old-spelling-aliases"];

pub(super) fn report(summary: &Value) -> &Value {
    let rounds = get_field(summary, "rounds").and_then(Value::as_array).unwrap();
    assert_eq!(rounds.len(), 1);
    let ladders = get_field(&rounds[0], "site_ladders").unwrap();
    assert_eq!(get_field(summary, "site_ladders"), Some(&Value::Bool(true)));
    assert_eq!(get_u64(summary, "judge_rounds"), get_u64(ladders, "judge_rounds"));
    ladders
}

pub(super) fn rows<'a>(object: &'a Value, name: &str) -> &'a [Value] {
    get_field(object, name).and_then(Value::as_array).unwrap()
}

#[test]
fn wp489_zero_is_judged_then_pinned_before_replanning() {
    let root = test_root("wp463-zero");
    let source = r"namespace legacy { int f() { return 0; } }
#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)
int main() { return XX(legacy::f()); }
namespace legacy { struct S {}; int other(S) { return 1; } }
";
    let summary = run_with_options(&root, "3", source, "", &[], PIN_OPTIONS);
    let result = report(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{result:?}");
    assert_eq!(get_u64(&summary, "pins_added"), Some(1));
    let at = |name: &str| {
        rows(result, "sites")
            .iter()
            .find(|r| get_u64(r, "lo") == Some(source.find(name).unwrap() as u64))
            .unwrap()
    };
    let zero = at("legacy::f");
    assert_eq!(get_u64(zero, "rung"), Some(0));
    let pins = rows(result, "pins");
    assert_eq!(pins.len(), 1);
    assert_eq!(get_u64(&pins[0], "lo"), get_u64(zero, "lo"));
    let evidence = rows(zero, "refutations");
    assert_eq!(evidence.len(), 1);
    assert_eq!(get_u64(&evidence[0], "rung"), Some(0));
    assert_eq!(get_str(&evidence[0], "reason"), Some("diagnostic"));
    assert_eq!(get_str(at("S)"), "comparison"), Some("confirmed"));
    assert!(rows(at("S)"), "refutations").is_empty(), "{result:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains("+namespace acme { struct S") && !patch.contains("+namespace acme { int f"),
        "{patch}"
    );
    wp343_compile_image(
        "wp463-zero",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

// Moving v1 alone makes the unedited using-declaration select ::a::f
// instead of legacy::v1::a::f. Both have type int(int), but return
// different values. The reader must catch the silent change in g.
const SHADOW: &str = "namespace a { inline int f(int) { return 2; } }
namespace legacy { inline namespace v1 { namespace a { inline int f(int) { return 1; } } } }
namespace legacy { using a::f; inline int g() { return f(1); } }
int main() { return legacy::g()-1; }";

// WP-466 can move the using-declaration independently of g.
// Keep both for the rejected-reader case so that the call really rebinds.
const KEEP_SHADOW: &str = "stay legacy::g\nstay legacy::f\n";

#[test]
fn wp466_separate_using_declaration_preserves_the_call() {
    let root = test_root("wp466-move-using");
    let summary = run_with_options(
        &root,
        "3",
        &format!("{SHADOW}\n"),
        "stay legacy::g\n",
        &[],
        &["--site-ladders"],
    );
    let result = report(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(rows(result, "pins").is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains("namespace acme { using a::f;") && patch.contains("return ::acme::f(1)"),
        "{patch}"
    );
    let program = root.join("program");
    let linked = oracle::oracle()
        .link()
        .args(["-std=c++20", "-ivfsoverlay"])
        .arg(root.join("vfs.json"))
        .arg(root.join("src/m.cpp"))
        .arg("-o")
        .arg(&program)
        .output()
        .unwrap();
    assert!(linked.status.success(), "{}", String::from_utf8_lossy(&linked.stderr));
    assert!(proc::program(&program).status().unwrap().success());
}

#[test]
fn wp463_rejected_reader_vetoes_an_image_with_all_slots_confirmed() {
    let root = test_root("wp463-reader-veto");
    let summary =
        run_with_options(&root, "3", &format!("{SHADOW}\n"), KEEP_SHADOW, &[], &["--site-ladders"]);
    let result = report(&summary);
    let round = &rows(&summary, "rounds")[0];
    let [pass, retry] = rows(round, "judge_passes") else { panic!("{round:?}") };
    assert_eq!(get_u64(pass, "m4.rq.cert.post"), Some(1));
    for field in ["m4.rq.judge.blinded", "m4.rq.judge.unobserved"] {
        assert_eq!(get_u64(pass, field), Some(0));
    }
    // WP-465 includes attributed reader findings in the refuted count.
    // No slot binding was rejected, but two unchanged names were.
    assert_eq!(get_u64(pass, "m4.rq.judge.refuted"), Some(2));
    assert_eq!(get_u64(pass.get("sites_by_class").unwrap(), "finding"), Some(2));
    assert_eq!(get_u64(retry, "m4.rq.judge.refuted"), Some(0));
    assert!(rows(pass, "judge_unattributed_observers").is_empty());
    let [rejected, rechecked] = rows(result, "blame") else { panic!("{result:?}") };
    assert_eq!(rejected.get("overlay"), pass.get("overlay"));
    assert!(
        rows(rejected.get("run_wide").unwrap(), "reasons").contains(&Value::Str("mismatch".into()))
    );
    let changed = rows(rejected, "refutations")
        .iter()
        .find(|row| get_str(row.get("evidence").unwrap(), "kind") == Some("Changed"))
        .unwrap();
    let call = SHADOW.find("f(1)").unwrap() as u64;
    assert_eq!(get_str(changed, "blame"), Some("unedited"));
    assert_eq!(get_u64(changed.get("target").unwrap(), "lo"), Some(call));
    let evidence = changed.get("evidence").unwrap();
    assert_eq!(get_u64(evidence.get("pre").unwrap(), "offset"), Some(call));
    assert_eq!(get_u64(evidence.get("post").unwrap(), "offset"), Some(call - 2));
    assert_eq!(rows(result, "pins").len(), 1);
    assert!(rows(result.get("withdrawal").unwrap(), "events").is_empty());
    assert!(rows(rejected, "refutations").iter().all(
        |r| get_str(r, "reason") == Some("finding") && get_str(r, "blame") == Some("unedited")
    ));
    let [pin] = rows(result, "pins") else { panic!("{result:?}") };
    assert_eq!(pin.get("verify_round"), pass.get("verify_round"));
    assert_eq!(get_str(pin, "reason"), Some("finding"));
    assert_eq!(rechecked.get("overlay"), retry.get("overlay"));
    assert!(rows(rechecked, "refutations").is_empty());
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    assert!(rows(&summary, "changed_files").is_empty());
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    assert_ne!(rejected.get("overlay"), summary.get("overlay"));
    assert_eq!(rechecked.get("overlay"), summary.get("overlay"));
    assert_eq!(
        round.get("publication").unwrap().get("verify_round"),
        rechecked.get("verify_round")
    );
}

fn check_opening_pins(class: &str, source: &str, summary: &Value) {
    let result = report(summary);
    let pins = rows(result, "pins");
    assert!(rows(result, "shared_writes").is_empty(), "{class} {pins:?}");
    assert!(!pins.iter().any(|p| get_str(p, "reason") == Some("same_side")));
    if !matches!(class, "found_split" | "pasted") {
        return;
    }
    let sides = summary.get("sides").unwrap();
    assert!(pins.iter().all(|pin| rows(sides, "stayers").contains(pin.get("key").unwrap())));
    let blame = rows(result, "blame");
    // WP-609. The changed definition of k<int> names the call in the pass
    // in which the changed template names k: one judgment gives both pins.
    assert_eq!(rows(result, "replans").len(), 1);
    if class == "found_split" {
        let [first, second] = pins else { panic!("{pins:?}") };
        assert_eq!(first.get("unit"), Some(&Value::Bool(true)));
        assert_eq!(get_str(second, "reason"), Some("finding"));
        assert_eq!(get_u64(second, "lo"), Some(source.find("legacy::f(t)").unwrap() as u64));
        assert_eq!(second.get("verify_round"), blame[0].get("verify_round"));
        assert_eq!(rows(sides, "movers").len(), 1);
    } else {
        let [pin] = pins else { panic!("{pins:?}") };
        assert_eq!(get_str(pin, "reason"), Some("diagnostic"));
        assert_eq!(get_u64(pin, "rung"), Some(0));
        assert_eq!(get_u64(pin, "lo"), Some(source.find("legacy::k").unwrap() as u64));
        assert_eq!(get_u64(&blame[0], "sites_refuted"), Some(1));
        assert_eq!(get_u64(&blame[0], "units_refuted"), Some(0));
        assert!(rows(sides, "movers").is_empty());
    }
    assert_eq!(pins[0].get("verify_round"), blame[0].get("verify_round"));
}

/// The offers for `S` in `sizeof(S)`, by the declaration of `S` that it finds.
fn check_tag_declares(source: &str, result: &Value) {
    let (sites, pins) = (rows(result, "sites"), rows(result, "pins"));
    let passes = rows(result, "blame");
    let offset = source.find("sizeof(S)").unwrap() + "sizeof(".len();
    if source.find("struct S;").unwrap() < offset {
        // WP-557. Kiln WP-5497 records the declaration that lookup
        // finds, the second S. It stays with f, so S is kept as
        // written and has no offer.
        let used = sites.iter().find(|s| get_u64(s, "lo") == Some(offset as u64)).unwrap();
        assert_eq!(rows(used, "classes"), [Value::Str("unedited".into())]);
        assert_eq!(get_u64(used, "candidates"), Some(0));
        assert!(passes.iter().all(|p| get_field(p, "unobserved_writes").is_none()));
        assert!(pins.is_empty());
    } else {
        // WP-471. The offer for S in sizeof(S) has no observable
        // binding, and its absence cannot authorize a pin. WP-726: S stays
        // before the first judgment, since an image would move only one of
        // its declarations.
        let [step] = rows(result, "unwritten_openings") else { panic!("{result:?}") };
        let [unit] = rows(step, "units") else { panic!("{step:?}") };
        assert_eq!(get_str(unit, "name"), Some("legacy::S"));
        assert!(pins.is_empty(), "{pins:?}");
        assert!(passes.iter().all(|p| rows(p, "refutations").is_empty()));
    }
}

/// The units of openings that are not written stay before the first pin.
fn check_pins_added(class: &str, summary: &Value) {
    let result = report(summary);
    let unwritten = rows(result, "unwritten_openings").iter().map(|step| rows(step, "units").len());
    let added = rows(result, "pins").len() + unwritten.sum::<usize>();
    assert_eq!(get_u64(summary, "pins_added"), Some(added as u64), "{class}");
}

#[test]
fn wp463_former_refusals_are_sites() {
    let cases = [
        ("shadow_declined", SHADOW, KEEP_SHADOW),
        ("linkage_identity", "namespace legacy { enum class Mode { A }; using ModeAlias = Mode; int handle(ModeAlias); inline int moves() {return 7;} }
int main() { return legacy::handle(legacy::Mode::A) - legacy::moves(); }", ""),
        // The macro prevents a wrap of the mixed opening. That leaves
        // no exact image lookup for Base in the staying function.
        ("spell_rejected", "namespace legacy {int a() {return 0;} int b(){return 1;} }
#define namespace namespace
namespace legacy { struct Base { int v = 1; }; }
namespace legacy { int stay() { Base b; return b.v - 1; } }
int main() {return legacy::stay();}", "stay legacy::a\nstay legacy::stay\n"),
        // The second S declares the tag again. Moving its definition
        // alone would leave sizeof looking at an incomplete type.
        ("tag_declares", "namespace legacy {struct S {}; }
namespace legacy { struct S; int f(){return sizeof(S)-1;} }
#define namespace namespace
int main(){return legacy::f();}", "stay legacy::f\n"),
        // The same with the second S after its use, which finds the definition.
        ("tag_declares", "namespace legacy {struct S {}; }
namespace legacy { int f(){return sizeof(S)-1;} struct S; }
#define namespace namespace
int main(){return legacy::f();}", "stay legacy::f\n"),
        ("stay_not_honoured", "namespace legacy {
int m1() { return 1; }
int s() { return 2; }
int m2() { return 3; }
}
#define namespace namespace
int main() {return legacy::m1()-1;}", "stay legacy::s()\n"),
        ("uses_disagree", "namespace legacy { inline int v = 1; namespace inner { inline int v = 2; } }
namespace other { namespace legacy = ::legacy::inner; }
#define BOTH(x) inline int f1() { return x; } namespace other { inline int f2() { return x; } }
BOTH(legacy::v)
int main() { return f1() * 10 + other::f2() == 12 ? 0 : 1; }", ""),
        ("pasted", "#define PV(e) ((e) + e##v)
namespace legacy { inline int k = 1; inline int kv = 2; }
int main() { return PV(legacy::k) - 3; }", ""),
        ("found_split", "namespace legacy {
inline int f(int) { return 1; }
inline int f(long) { return 2; }
template<class T> int k(T t) { return legacy::f(t); }
inline int unrelated() { return 0; }
}
int main() { return legacy::k(1) == 1 ? legacy::unrelated() : 1; }", "stay legacy::f(long)\n"),
        ("unnamed_view", "namespace legacy { namespace { inline int h() { return 3; } } }
namespace legacy { inline int g() { return h() - 3; } }
int main() { return legacy::g(); }", "stay legacy::g\n"),
    ];
    for (class, source, policy) in cases {
        let root = test_root(&format!("wp463-{class}"));
        let summary =
            run_with_options(&root, "3", &format!("{source}\n"), policy, &[], PIN_OPTIONS);
        let result = report(&summary);
        let sites = rows(result, "sites");
        assert!(!sites.is_empty(), "{class} {summary:?}");
        assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{class} {result:?}");
        assert!(matches!(get_str(&summary, "stop_reason"), Some("base_verified" | "refusal_free")));
        assert!(get_u64(result, "judge_rounds").is_some_and(|n| (1..=3).contains(&n)));
        let pins = rows(result, "pins");
        check_opening_pins(class, source, &summary);
        check_pins_added(class, &summary);
        if class == "tag_declares" {
            check_tag_declares(source, result);
        }
        for pin in pins {
            if get_field(pin, "unit") == Some(&Value::Bool(true)) {
                // WP-571: a stale row names an entity, not a site.
                if get_str(pin, "reason") == Some("split") {
                    assert_eq!(get_str(pin, "target"), get_str(pin, "key"));
                    continue;
                }
                // WP-465: the finding names the declaration of k. The site
                // is the call, which the changed k<int> names (WP-609).
                assert_eq!(class, "found_split");
                let first = &rows(result, "blame")[0];
                assert_eq!(get_u64(first, "sites_refuted"), Some(1));
                assert_eq!(get_u64(first, "units_refuted"), Some(1));
                let finding = &rows(first, "refutations")[0];
                assert_eq!(get_str(finding, "reason"), Some("finding"));
                assert_eq!(get_str(finding, "blame"), Some("unit"));
                assert_eq!(get_str(finding, "target"), get_str(pin, "key"));
                assert_eq!(get_u64(first, "verify_round"), get_u64(pin, "verify_round"));
                let detail = get_field(finding, "evidence").unwrap();
                assert_eq!(get_str(detail, "key"), get_str(pin, "key"));
                assert_eq!(get_u64(get_field(detail, "post").unwrap(), "line"), Some(4));
                continue;
            }
            assert!(sites.iter().any(|s| {
                get_str(pin, "path") == get_str(s, "path")
                    && get_u64(pin, "lo") == get_u64(s, "lo")
                    && rows(s, "refutations").iter().any(|r| {
                        get_u64(pin, "verify_round") == get_u64(r, "verify_round")
                            && get_u64(pin, "rung") == get_u64(r, "rung")
                            && get_str(pin, "reason") == get_str(r, "reason")
                    })
            }));
        }
        // The refusal belongs to the initial map. It can disappear
        // after the planner knows the pin.
        let initial = rows(result, "replans").first().unwrap_or(result);
        assert!(
            get_field(initial, "counts").and_then(|c| get_u64(c, class)).is_some_and(|n| n > 0),
            "missing {class} in {result:?}"
        );
        if initial == result {
            assert!(sites.iter().any(|s| rows(s, "classes").contains(&Value::Str(class.into()))));
        }
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        wp343_compile_image(class, &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
    }
}

#[test]
fn wp463_contested_shared_header_has_no_pre_judge_pin() {
    let root = test_root("wp463-contested");
    let attempt = |limit| {
        run_with_options(
            &root,
            limit,
            "namespace legacy { inline int f(){return 1;} }\n#include \"shared.h\"\nint main(){return use();}\n",
            "",
            &[
                ("shared.h", "inline int use(){return legacy::f();}\n"),
                (
                    "other.cpp",
                    "namespace other { namespace legacy { inline int f(){return 2;} }\n#include \"shared.h\"\n}\n",
                ),
            ],
            &["--site-ladders"],
        )
    };
    // The readers refute `acme::f` and `::acme::f`. The third choice has the
    // original spelling and a forwarder (WP-610: it had none left while one
    // text was two steps).
    let three = attempt("3");
    assert_eq!(get_str(&three, "stop_reason"), Some("refusal_free"));
    assert_eq!(rows(three.get("sides").unwrap(), "movers").len(), 1);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("namespace legacy { using ::acme::f; }"), "{patch}");
    let value = &["m.cpp", "other.cpp"];
    same_value(&root, get_str(&three, "overlay").unwrap(), value, "use()", 11);
    let summary = attempt("2");
    let result = report(&summary);
    assert_eq!(get_field(result, "counts").and_then(|c| get_u64(c, "contested")), Some(1));
    let shared = rows(result, "sites")
        .iter()
        .find(|s| get_str(s, "path").unwrap().ends_with("shared.h"))
        .unwrap();
    assert_eq!(get_u64(shared, "rung"), Some(0));
    let rejected = rows(shared, "refutations");
    let rungs: Vec<_> = rejected.iter().map(|r| get_u64(r, "rung").unwrap()).collect();
    assert_eq!(rungs, [1, 2, 0]);
    assert!(rows(shared, "base_readers").is_empty());
    assert!(get_u64(result, "judge_rounds").unwrap() <= 2);
    // A reset after abandonment would also leave every site at zero.
    // Require a judged identity after withdrawal of the rejected reader.
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    assert!(rows(&summary, "changed_files").is_empty());
    let withdrawal = result.get("withdrawal").unwrap();
    let [recheck] = rows(withdrawal, "recheck_rounds") else { panic!("{withdrawal:?}") };
    let [event] = rows(withdrawal, "events") else { panic!("{withdrawal:?}") };
    assert!(event.get("base_only").is_none());
    assert_eq!(event.get("verify_round"), result.get("terminal_verify_round"));
    assert_eq!(
        rows(&summary, "rounds")[0].get("publication").unwrap().get("verify_round"),
        Some(recheck)
    );
    assert!(rows(result, "pins").is_empty());
    assert!(!rows(result, "sites").is_empty());
    assert_eq!(get_u64(&summary, "pins_added"), Some(rows(result, "pins").len() as u64));
}

#[test]
fn wp465_both_diagnostics_refute_their_own_site_in_the_first_round() {
    let root = test_root("wp465-two");
    let source = r"namespace legacy { int foo() { return 0; } }
namespace legacy { int bar() { return 1; } }
#define DISCARD_PASTE(...)
#define BOTH(x) (#x, DISCARD_PASTE(prefix_ ## x) x)
int a() { return BOTH(legacy::foo()); }
int b() { return BOTH(legacy::bar()); }
namespace legacy { int independent() { return 3; } }
";
    let summary = run_with_options(&root, "3", source, "", &[], PIN_OPTIONS);
    let result = report(&summary);
    let rounds = rows(result, "blame");
    let first = &rounds[0];
    assert_eq!(get_u64(first, "sites_refuted"), Some(2), "{rounds:?}");
    let evidence = rows(first, "refutations");
    let each: std::collections::BTreeSet<_> = evidence
        .iter()
        .filter_map(|r| {
            if get_str(r, "reason") != Some("diagnostic") || get_str(r, "blame") != Some("unedited")
            {
                return None;
            }
            get_u64(get_field(r, "target")?, "lo")
        })
        .collect();
    assert_eq!(
        each,
        ["legacy::foo", "legacy::bar"].map(|name| source.find(name).unwrap() as u64).into(),
        "{first:?}"
    );
    assert_eq!(get_u64(get_field(first, "counts").unwrap(), "unattributed"), Some(0));
    assert_eq!(get_u64(&summary, "pins_added"), Some(2));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(rounds.len(), 2);
    assert!(rows(&rounds[1], "refutations").is_empty());
}

#[test]
fn wp466_two_counts_and_an_adl_repair_after_the_judge() {
    let root = test_root("wp466-repair");
    let src = r"namespace legacy { struct T {}; }
namespace legacy { int operator+(T,T) { return 3; } }
namespace legacy { int other(); int other() { return 2; } }
int main() { legacy::T t; return t + t - legacy::other() - 1; }
";
    let summary = run_with_options(
        &root,
        "4",
        src,
        "stay legacy::T\n",
        &[],
        &["--site-ladders", "--declared", root.join("declared").to_str().unwrap()],
    );
    let result = report(&summary);
    let census = get_field(&summary, "stayer_census").unwrap();
    let written = get_field(census, "written_declarations").unwrap();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();

    assert_eq!(get_u64(census, "movers").unwrap() + get_u64(census, "stayers").unwrap(), 3);
    assert_eq!(get_u64(written, "movers").unwrap() + get_u64(written, "stayers").unwrap(), 4);
    assert_eq!(get_field(census, "moved_pct"), Some(&Value::Float(66.7)));
    assert_eq!(get_field(written, "moved_pct"), Some(&Value::Float(75.0)));
    assert!(patch.contains("using ::acme::operator+;") && !patch.contains("using namespace"));
    assert_eq!(get_u64(result, "judge_rounds"), Some(2));
    assert!(rows(result, "pins").is_empty());
    let repairs = rows(result, "repairs");
    assert_eq!(repairs.len(), 1);
    assert_eq!(get_str(&repairs[0], "kind"), Some("forwarder"));
    assert_eq!(rows(&repairs[0], "created").len(), 2);
    wp512_created::verify(&root, &summary, 2);
    wp343_compile_image(
        "wp466-repair",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn wp466_ordinary_lookup_and_instantiated_friends() {
    for (tag, src, policy) in [
        (
            "ordinary",
            r"namespace legacy { inline int f(int x) {return x;} }
namespace legacy { template<class T> inline int call(T x) { return f(x); } }
namespace legacy { int unrelated() { return 3; } }
int main() { return legacy::call(3) - legacy::unrelated(); }
",
            "stay legacy::call\n",
        ),
        (
            "wrap",
            r"namespace legacy { struct S; }
namespace legacy { int f(struct S *p) {return p ? 1 : 0;} int other() { return 3; } }
int main() { return legacy::f(nullptr) + legacy::other() - 3; }
",
            "stay legacy::S\n",
        ),
        (
            "friends",
            r"namespace legacy { template<class T> struct C { friend int f(C) { return 0; } }; }
int main() {return f(legacy::C<int>{}) + f(legacy::C<long>{}); }
",
            "",
        ),
    ] {
        let root = test_root(&format!("wp466-{tag}"));
        let summary = run_with_options(
            &root,
            "4",
            src,
            policy,
            &[],
            &["--site-ladders", "--declared", root.join("declared").to_str().unwrap()],
        );
        let result = report(&summary);
        let census = get_field(&summary, "stayer_census").unwrap();
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        let repairs = rows(result, "repairs");
        match tag {
            "ordinary" => {
                wp512_created::verify(&root, &summary, 2);
                assert_eq!(get_u64(result, "judge_rounds"), Some(2));
                assert_eq!(repairs.len(), 1);
                assert_eq!(get_str(&repairs[0], "kind"), Some("forwarder"));
                assert!(patch.contains("using ::acme::f;"));
                assert!(patch.contains("+namespace acme { int unrelated()"));
            }
            "wrap" => {
                assert!(repairs.is_empty());
                assert!(patch.contains("struct ::legacy::S *p"));
            }
            _ => {
                assert_eq!(get_u64(census, "movers"), Some(4));
                let written = get_field(census, "written_declarations").unwrap();
                assert_eq!(get_u64(written, "movers"), Some(2));
                assert_eq!(get_u64(written, "stayers"), Some(0));
            }
        }
        assert!(rows(result, "pins").is_empty());
        wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
    }
}

#[test]
fn wp466_forwarder_overload_change_is_refuted() {
    let root = test_root("wp466-overload");
    let src = r"namespace acme { inline int f(int) {return 9;} }
namespace legacy { inline int f(long x) {return x;} }
namespace legacy { template<class T> inline int call(T x) { return f(x); } }
namespace legacy { int unrelated() { return 3; } }
int main() { return legacy::call(3) - legacy::unrelated(); }
";
    let summary =
        run_with_options(&root, "5", src, "stay legacy::call\n", &[], &["--site-ladders"]);
    let result = report(&summary);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let repairs = rows(result, "repairs");
    assert_eq!(get_str(&repairs[0], "kind"), Some("forwarder"));
    wp512_created::rejected_call(&root, &summary, &rows(result, "blame")[1]);
    // WP-465 locates the changed binding in the caller. The bad import
    // is withdrawn and only the unrelated declaration can still move.
    assert_eq!(get_u64(result, "judge_rounds"), Some(3));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(repairs.len(), 2);
    assert_eq!(get_str(&repairs[1], "kind"), Some("co_location"));
    assert_eq!(get_u64(&repairs[0], "lo"), get_u64(&repairs[1], "lo"));
    assert_eq!(
        get_u64(&repairs[1], "verify_round"),
        get_u64(&rows(result, "blame")[1], "verify_round")
    );
    assert!(rows(&rows(result, "blame")[2], "refutations").is_empty());
    assert!(
        patch.contains("+namespace acme { int unrelated()") && !patch.contains("using ::acme::f"),
        "{patch}"
    );
    assert_eq!(get_u64(get_field(&summary, "stayer_census").unwrap(), "movers"), Some(1));
    wp343_compile_image(
        "wp466-overload",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// The forwarder added on the last choice changes the overload. The bad
/// reader must lose its edits, but the independent move still has a chance.
fn check_withdrawal(shared: bool) {
    let root = test_root(if shared { "wp463-withdraw-shared" } else { "wp463-withdraw" });
    let overloads = r"namespace acme { inline int f(int) {return 9;} }
namespace legacy { inline int f(long x) {return x;} }
namespace legacy { template<class T> inline int call(T x) { return f(x); } }
";
    let mut files = Vec::new();
    let header = format!("#ifdef BAD\n{overloads}#endif\n");
    let (bad, good) = if shared {
        files.push(("common.h", header.as_str()));
        // Another reader vouches for common.h. The first withdrawal only
        // removes private_move. The bad import still fails the recheck.
        (
            String::from(
                "#define BAD\n#include \"common.h\"\nint bad() { return legacy::call(3); }\nnamespace legacy { int private_move() {return 0;} }\n",
            ),
            "#include \"common.h\"\nnamespace legacy { int unrelated() {return 3;} }\nint bad();\nint main(){return bad()-legacy::unrelated();}\n",
        )
    } else {
        // The physical stay must cross files from both's declaration to
        // its definition, without undoing unrelated in the same file.
        (
            format!(
                "{overloads}int bad() {{ return legacy::call(3); }}\nnamespace legacy {{ int both(); }}\n"
            ),
            "namespace legacy { int both() {return 0;} }\nnamespace legacy { int unrelated() {return 3;} }\nint bad();\nint main(){return legacy::both()+bad()-legacy::unrelated();}\n",
        )
    };
    files.push(("good.cpp", good));
    let summary =
        run_with_options(&root, "1", &bad, "stay legacy::call\n", &files, &["--site-ladders"]);
    let result = report(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("partial"));
    assert_eq!(get_u64(result, "judge_rounds"), Some(1));
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
    let withdrawn = result.get("withdrawal").unwrap();
    let readers = rows(withdrawn, "readers");
    assert_eq!(readers.len(), 1);
    let frozen = rows(&summary, "frozen_observers");
    assert_eq!(frozen.len(), 1);
    assert_eq!(frozen[0].get("observer"), Some(&readers[0]));
    assert_eq!(get_str(&frozen[0], "cause"), Some("verify_rejected"));
    assert!(get_str(&frozen[0], "main_path").unwrap().ends_with("/m.cpp"));
    assert_eq!(get_u64(&frozen[0], "marginal_units"), Some(2));
    assert_eq!(rows(withdrawn, "entities").len(), 2);
    let checks = rows(withdrawn, "recheck_rounds");
    assert_eq!(checks.len(), if shared { 2 } else { 1 });
    assert_eq!(withdrawn.get("multiple_rechecks"), Some(&Value::Bool(shared)));
    let blame = rows(result, "blame");
    assert_eq!(blame.len(), 2 + checks.len());
    let events = rows(withdrawn, "events");
    assert_eq!(events.len(), checks.len());
    for (i, event) in events.iter().enumerate() {
        assert_eq!(event.get("verify_round"), blame[i + 1].get("verify_round"));
        assert!(!rows(&blame[i + 1], "refutations").is_empty());
        assert_eq!(Some(&checks[i]), blame[i + 2].get("verify_round"));
    }
    let last = blame.last().unwrap();
    assert!(rows(last, "refutations").is_empty());
    assert_eq!(last.get("overlay"), summary.get("overlay"));
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("verify_round"), checks.last());
    assert!(rows(gate, "rejected").is_empty());
    assert_eq!(get_u64(gate, "frozen_added"), Some(1));
    assert_eq!(get_u64(summary.get("stayer_census").unwrap(), "movers"), Some(1));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains("+namespace acme { int unrelated()") && !patch.contains("using ::acme::f"),
        "{patch}"
    );
    assert_eq!(rows(&summary, "changed_files").len(), 1);
    let program = root.join("program");
    let linked = oracle::oracle()
        .link()
        .args(["-std=c++20", "-ivfsoverlay"])
        .arg(root.join("vfs.json"))
        .arg(root.join("src/m.cpp"))
        .arg(root.join("src/good.cpp"))
        .arg("-o")
        .arg(&program)
        .output()
        .unwrap();
    assert!(linked.status.success(), "{}", String::from_utf8_lossy(&linked.stderr));
    assert!(proc::program(&program).status().unwrap().success());
}

#[test]
fn wp463_withdrawal_keeps_a_rechecked_move_across_redeclarations() {
    check_withdrawal(false);
}

#[test]
fn wp463_withdrawal_rechecks_again_when_a_shared_header_still_rejects() {
    check_withdrawal(true);
}

#[test]
fn wp463_one_choice_requires_a_terminal_comparison_before_publication() {
    let root = test_root("wp463-terminal");
    let source = r"namespace legacy { int f() { return 0; } }
#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)
int main() { return XX(legacy::f()); }
namespace legacy { int other() { return 1; } }
";
    let summary = run_with_options(&root, "1", source, "", &[], PIN_OPTIONS);
    let result = report(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{result:?}");
    assert_eq!(get_u64(result, "judge_rounds"), Some(1));
    let terminal = get_u64(result, "terminal_verify_round").unwrap();
    let pins = rows(result, "pins");
    assert_eq!(pins.len(), 1);
    assert_ne!(get_u64(&pins[0], "verify_round"), Some(terminal));
    assert_eq!(get_u64(&pins[0], "rung"), Some(0));
    wp495_census::check(&summary, 1, 1, 50.0, &[("S6:pin", 1)]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains("+namespace acme { int other") && !patch.contains("+namespace acme { int f"),
        "{patch}"
    );
    wp343_compile_image(
        "wp463-terminal",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

/// Restoring the contested reference after its one choice breaks m.cpp.
/// A second reader shares the spelling but resolves it inside other.
fn withdraw_contested(shared: bool) {
    let root = test_root(if shared { "wp463-shared-withdraw" } else { "wp463-withdraw" });
    let f = "namespace legacy { inline int f(){return 1;} }\n";
    let mut header = String::new();
    let mut bad = String::from("#define BAD\n");
    if shared {
        header = format!("#ifdef BAD\n{f}#endif\n");
        bad.push_str("namespace legacy { int private_move() {return 0;} }\n");
    } else {
        bad.push_str(f);
        bad.push_str("namespace legacy { int both(); }\n");
    }
    header.push_str("inline int use(){return legacy::f();}\n");
    bad.push_str("#include \"shared.h\"\nint bad() {return use();}\n");
    let mut good = String::from(
        "namespace other { namespace legacy { inline int f(){return 2;} }\n#include \"shared.h\"\n}\nnamespace legacy { int unrelated() {return 3;} }\nint bad();\n",
    );
    if shared {
        good.push_str("int main(){return bad()+other::use()-legacy::unrelated();}\n");
    } else {
        good.push_str("namespace legacy { int both() {return 0;} }\nint main(){return legacy::both()+bad()+other::use()-legacy::unrelated();}\n");
    }
    let summary = run_with_options(
        &root,
        "1",
        &bad,
        "",
        &[("shared.h", &header), ("good.cpp", &good)],
        &["--site-ladders"],
    );
    let result = report(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("partial"));
    assert_eq!(get_u64(result, "judge_rounds"), Some(1));
    assert_eq!(get_u64(&summary, "pins_added"), Some(0));
    let withdrawn = result.get("withdrawal").unwrap();
    let readers = rows(withdrawn, "readers");
    assert_eq!(readers.len(), 1);
    let frozen = rows(&summary, "frozen_observers");
    assert_eq!(frozen.len(), 1);
    assert_eq!(frozen[0].get("observer"), Some(&readers[0]));
    assert_eq!(get_str(&frozen[0], "cause"), Some("verify_rejected"));
    assert!(get_str(&frozen[0], "main_path").unwrap().ends_with("/m.cpp"));
    assert_eq!(get_u64(&frozen[0], "marginal_units"), Some(2));
    assert_eq!(rows(withdrawn, "entities").len(), 2);
    wp495_census::check(&summary, 1, 2, 33.3, &[("S8:verify_rejected", 2)]);
    let checks = rows(withdrawn, "recheck_rounds");
    assert_eq!(checks.len(), if shared { 2 } else { 1 });
    assert_eq!(withdrawn.get("multiple_rechecks"), Some(&Value::Bool(shared)));
    let blame = rows(result, "blame");
    assert_eq!(blame.len(), 2 + checks.len());
    let events = rows(withdrawn, "events");
    assert_eq!(events.len(), checks.len());
    for (i, event) in events.iter().enumerate() {
        assert_eq!(event.get("verify_round"), blame[i + 1].get("verify_round"));
        assert!(rows(event, "readers").contains(&readers[0]));
        assert_eq!(Some(&checks[i]), blame[i + 2].get("verify_round"));
    }
    let last = blame.last().unwrap();
    assert_ne!(last.get("overlay"), blame[1].get("overlay"));
    assert_eq!(last.get("overlay"), summary.get("overlay"));
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("verify_round"), checks.last());
    assert!(rows(gate, "rejected").is_empty());
    assert_eq!(get_u64(gate, "frozen_added"), Some(1));

    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains("+namespace acme { int unrelated()")
            && !patch.contains("+namespace acme { int both"),
        "{patch}"
    );
    assert_eq!(rows(&summary, "changed_files").len(), 1);
    let program = root.join("program");
    let linked = oracle::oracle()
        .link()
        .args(["-std=c++20", "-ivfsoverlay"])
        .arg(root.join("vfs.json"))
        .arg(root.join("src/m.cpp"))
        .arg(root.join("src/good.cpp"))
        .arg("-o")
        .arg(&program)
        .output()
        .unwrap();
    assert!(linked.status.success(), "{}", String::from_utf8_lossy(&linked.stderr));
    assert!(proc::program(&program).status().unwrap().success());
}

#[test]
fn wp463_withdraw_contested_private() {
    withdraw_contested(false);
}
#[test]
fn wp463_withdraw_contested_shared() {
    withdraw_contested(true);
}

/// Keep the source paths identical, including for positional keys. This
/// complements the unequal-rank tests that permute arrivals inside the sweep.
#[test]
fn wp463_unit_order_and_parallelism_preserve_the_judged_image() {
    let root = test_root("wp463-order");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    fs::write(src.join("lib.h"), "namespace legacy { inline int f() {return 0;} }\n").unwrap();
    fs::write(src.join("a.cpp"), "#include \"lib.h\"\nint a(){return legacy::f();}\n").unwrap();
    fs::write(
        src.join("b.cpp"),
        "#include \"lib.h\"\nint a(); int main(){return a()+legacy::f();}\n",
    )
    .unwrap();
    let run = |jobs: &str, units: &[&str]| {
        let cdb = write_cdb(&src, oracle::oracle().as_command_word(), units);
        let mut args = os(&[
            "migrate",
            "run",
            "--from",
            "legacy",
            "--to",
            "acme",
            "--site-ladders",
            "-j",
            jobs,
        ]);
        let summary = root.join(format!("summary-{jobs}.json"));
        let patch = root.join(format!("final-{jobs}.patch"));
        for (flag, path) in [
            ("--db", cdb),
            ("--owned", src.clone()),
            ("--store", root.join(format!("store-{jobs}"))),
            ("--summary", summary.clone()),
            ("--patch", patch.clone()),
        ] {
            args.extend([flag.into(), path.into()]);
        }
        let (code, out, err) = run_slip_env(&args, Some("1"));
        assert_eq!(code, 0, "{out}\n{err}");
        let doc = json::parse(&fs::read(summary).unwrap()).unwrap();
        assert_eq!(get_str(&doc, "stop_reason"), Some("refusal_free"), "{doc:?}");
        let bytes = fs::read(patch).unwrap();
        assert!(!bytes.is_empty());
        // Reversing the database changes its digest and the origin
        // indices in the plan. Check each chain of IDs separately, then
        // compare the actual overlay files, spans and obligations.
        let result = report(&doc);
        let [judged] = rows(result, "blame") else { panic!("{result:?}") };
        assert_eq!(judged.get("overlay"), doc.get("overlay"));
        let id = Digest::from_hex(get_str(&doc, "overlay").unwrap()).unwrap();
        let store = Store::open(&root.join(format!("store-{jobs}")), Access::Shared).unwrap();
        let image = Overlay::from_bytes(&store.read_object(Object::Overlay, &id).unwrap().unwrap())
            .unwrap();
        let round = &rows(&doc, "rounds")[0];
        assert_eq!(image.edits, Digest::from_hex(get_str(round, "edit_set_id").unwrap()).unwrap());
        let choices = ["sites", "pins", "counts", "judge_rounds", "step_back_rounds", "withdrawal"]
            .map(|field| result.get(field).unwrap().clone());
        (
            choices,
            image.files,
            image.spellings,
            image.heads,
            image.spelling_roles,
            image.residue,
            bytes,
        )
    };
    assert_eq!(run("1", &["a.cpp", "b.cpp"]), run("2", &["b.cpp", "a.cpp"]));
}

/// Each repair needs an actual refutation of the recorded site. A successful
/// one-pass move, or pulling back the whole reader, cannot satisfy this check.
fn wp466_repair(
    tag: &str,
    src: &str,
    deps: &[(&str, &str)],
    site: &str,
    kind: &str,
    pins: usize,
) -> String {
    let root = test_root(tag);
    let options = if kind == "hard_pin" { PIN_OPTIONS } else { &["--site-ladders"] };
    let summary = run_with_options(&root, "3", src, "", deps, options);
    let r = report(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{r:?}");
    assert_eq!(get_u64(r, "judge_rounds"), Some(2));
    assert!(rows(&summary, "frozen_observers").is_empty());
    let [repair] = rows(r, "repairs") else { panic!("{r:?}") };
    let lo = src.find(site).unwrap() as u64;
    assert_eq!(get_u64(repair, "lo"), Some(lo));
    assert_eq!(get_str(repair, "kind"), Some(kind));
    let keys = rows(repair, "keys");
    assert_eq!(keys.len(), pins);
    assert_eq!(rows(r, "pins").len(), pins);
    for pin in rows(r, "pins") {
        assert!(keys.contains(pin.get("key").unwrap()));
        assert_eq!(pin.get("verify_round"), repair.get("verify_round"));
    }
    let direct = if kind == "hard_pin" {
        // #329 closes the pin over declaration identity. Only the key named
        // by the pasted use has a diagnostic at the repair site.
        let [direct, tied] = rows(r, "pins") else { panic!("{r:?}") };
        assert_ne!(direct.get("key"), tied.get("key"));
        assert_eq!(get_u64(direct, "lo"), Some(lo));
        assert_eq!(rows(direct, "classes"), ["pasted", "stringized"].map(|s| Value::Str(s.into())));
        assert_eq!(get_str(tied, "reason"), Some("same_side"));
        assert_eq!(tied.get("unit"), Some(&Value::Bool(true)));
        assert!(tied.get("repair").is_none());
        direct
    } else {
        let [direct] = rows(r, "pins") else { panic!("{r:?}") };
        direct
    };
    assert_eq!(get_str(direct, "repair"), Some(kind));
    assert_eq!(get_str(direct, "reason"), Some("diagnostic"));
    let site = rows(r, "sites").iter().find(|s| get_u64(s, "lo") == Some(lo)).unwrap();
    let [failure] = rows(site, "refutations") else { panic!("{site:?}") };
    assert_eq!(failure.get("verify_round"), repair.get("verify_round"));
    assert_eq!(failure.get("verify_round"), rows(r, "blame")[0].get("verify_round"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
    patch
}

#[test]
fn wp466_wrap_only_the_refuted_tag_in_a_shared_opening() {
    let src = "namespace acme { using S=int; }
namespace legacy { struct S; int other(){return 0;} }
int main(){return legacy::other();}
";
    let patch = wp466_repair("wp466-tag", src, &[], "S;", "wrap", 1);
    let words = patch.split_whitespace().collect::<Vec<_>>().join(" ");
    assert!(words.contains("namespace legacy { struct S; } namespace acme { int other()"));
    assert!(patch.contains("return acme::other()"));
}

#[test]
fn wp466_soft_s6_co_locates_the_caller_only_after_refutation() {
    // Kind 35 has a Pinned endpoint here. An unowned C-linkage function
    // has no fold entity. The dependent call retains the ordinary route.
    // Instantiate within the opening so the frame is unedited. With an
    // edited caller WP-465 must first refute that write (tested below).
    let src = "#include \"dep/fix.h\"
namespace legacy { template<class T> int g(T t){return fx(t);} template int g<int>(int); }
namespace legacy { int extra(){return 1;} }
int main(){return legacy::extra()-1;}
";
    let deps =
        [("dep/fix.h", "namespace legacy { extern \"C\" inline int fx(int x){return x;} }\n")];
    let patch = wp466_repair("wp466-soft", src, &deps, "fx(t)", "co_location", 1);
    assert!(patch.contains("return acme::extra()-1"));
    assert!(!patch.contains("using ::"));
}

#[test]
fn wp466_hard_pin_closes_over_the_separate_specialisation() {
    let src = "namespace legacy { template<class T> struct Box {}; }
namespace legacy { template<> struct Box<int> {}; }
#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) sizeof(x))
int main(){return XX(legacy::Box<long>)-1;}
namespace legacy { void extra(){} }
";
    let patch = wp466_repair("wp466-primary", src, &[], "legacy::Box", "hard_pin", 2);
    assert!(patch.contains("+namespace acme { void extra()"));
    assert!(!patch.contains("+namespace acme { template"));
}

#[test]
fn wp466_soft_s6_edited_instantiation_frame_is_refuted_first() {
    let src = "#include \"dep/fix.h\"
namespace legacy { template<class T> int g(T t){return fx(t);} }
namespace legacy { int extra(){return 1;} }
int main(){return legacy::g(1)-legacy::extra();}
";
    let deps =
        [("dep/fix.h", "namespace legacy { extern \"C\" inline int fx(int x){return x;} }\n")];
    let root = test_root("wp466-soft-frame");
    let summary = run_with_options(&root, "3", src, "", &deps, &["--site-ladders"]);
    let r = report(&summary);
    let first = &rows(&rows(r, "blame")[0], "refutations")[0];
    assert_eq!(get_str(first, "blame"), Some("edited"));
    assert_eq!(
        get_u64(first.get("target").unwrap(), "lo"),
        Some(src.find("legacy::g").unwrap() as u64)
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}

#[test]
fn wp463_withdrawal_refreshes_the_definition_set_of_a_kept_call() {
    let root = test_root("wp463-staying-overloads");
    let source = r#"
namespace legacy { inline int f(){return 1;} }
namespace legacy {
template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; }
}
template<class T> int call(T t) { return legacy::pick(t); }
#include "shared.h"
int bad() { return use() + call(0); }
"#;
    let good = r#"
namespace other { namespace legacy { inline int f(){return 2;} }
#include "shared.h"
}
namespace legacy { int unrelated() {return 3;} }
int bad();
int main(){return bad()+other::use()-legacy::unrelated();}
"#;
    let summary = run_with_options(
        &root,
        "1",
        source,
        "",
        &[("shared.h", "inline int use(){return legacy::f();}\n"), ("good.cpp", good)],
        &["--site-ladders"],
    );
    let report = report(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{report:?}");
    let withdrawn = report.get("withdrawal").unwrap();
    let [check] = rows(withdrawn, "recheck_rounds") else { panic!("{withdrawn:?}") };
    assert_eq!(
        rows(&summary, "rounds")[0].get("publication").unwrap().get("verify_round"),
        Some(check)
    );
    let at = source.find("legacy::pick(t)").unwrap();
    let call = rows(report, "sites").iter().find(|s| get_u64(s, "lo") == Some(at as u64)).unwrap();
    assert_eq!(get_str(call, "comparison"), Some("confirmed"), "{call:?}");
    assert_eq!(get_u64(call, "rung"), Some(0));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains("+namespace acme { int unrelated()") && !patch.contains("pick"),
        "{patch}"
    );
}

#[test]
fn wp463_withdrawal_then_refuted_unedited_binding_keeps_the_judged_remainder() {
    let root = test_root("wp463-refuted-after-withdrawal");
    // Withdrawing m.cpp's private opening restores the long overload but
    // initially leaves the int overload in the shared header moved.
    // Both overloads return int. The friend declaration keeps its type,
    // but its written reference now binds to the wrong overload.
    let source = r#"namespace legacy {inline int f(){return 1;}}
#include "lib.h"
namespace legacy { int pick(long); struct A { friend int ignored(decltype(pick(1))); }; }

#include "shared.h"
int bad(){return use();}
"#;
    let good = r#"namespace other {namespace legacy { inline int f(){return 2;} }
#include "shared.h"
}
#include "lib.h"
namespace legacy {int unrelated(){return 3;}}
"#;
    let summary = run_with_options(
        &root,
        "1",
        source,
        "",
        &[
            ("shared.h", "inline int use(){return legacy::f();}\n"),
            ("lib.h", "namespace legacy { int pick(int); }\n"),
            ("good.cpp", good),
        ],
        &["--site-ladders"],
    );
    let result = report(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{result:?}");
    let withdrawal = result.get("withdrawal").unwrap();
    let [first, second] = rows(withdrawal, "events") else { panic!("{withdrawal:?}") };
    assert!(!rows(first, "rejected_readers").is_empty());
    // WP-609. m.cpp is refused by its binding, and by the operands of the
    // friend declaration, which is the same change.
    let [refused] = rows(second, "rejected_readers") else { panic!("{second:?}") };
    let [frozen] = rows(&summary, "frozen_observers") else { panic!("{summary:?}") };
    assert_eq!(Some(refused), frozen.get("observer"));
    let [a, b] = rows(withdrawal, "recheck_rounds") else { panic!("{withdrawal:?}") };
    let slot = rows(result, "sites")
        .iter()
        .find(|s| get_u64(s, "lo") == Some(source.find("pick(1)").unwrap() as u64))
        .unwrap();
    assert_eq!(rows(slot, "classes"), &[Value::Str("unedited".into())]);
    let [failure] = rows(slot, "refutations") else { panic!("{slot:?}") };
    assert_eq!(failure.get("verify_round"), Some(a));
    assert_eq!(get_str(failure, "reason"), Some("binding"));
    assert_eq!(get_u64(failure, "rung"), Some(0));
    assert_eq!(get_str(slot, "comparison"), Some("confirmed"));
    assert_eq!(second.get("verify_round"), Some(a));
    assert_eq!(
        rows(&summary, "rounds")[0].get("publication").unwrap().get("verify_round"),
        Some(b)
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains("+namespace acme {int unrelated()") && !patch.contains("pick"),
        "{patch}"
    );
}

#[test]
fn wp476_first_repair_uses_strict_cover_records_with_qualified_placement() {
    // The conditional member envelope needs placement discovery. The pasted
    // call then pins f, so the next comparison must cover a real stayer.
    let source = r"#ifdef A6_SCOPE
#define WRAP namespace hidden {
WRAP
#undef WRAP
#define WRAP }
WRAP
#endif
namespace legacy {
#if 1
int a() { return 1; }
int b() { return 2; }
#endif
int c() { return 3; }
}
namespace legacy { int f() { return 0; } }
#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)
int main() { return XX(legacy::f()); }
";
    let root = test_root("wp476-qualified-repair");
    let summary = run_with_options(
        &root,
        "3",
        source,
        "",
        &[],
        &[
            "--closed-world",
            "--placement-assumptions",
            "--site-ladders",
            "--no-old-spelling-aliases",
        ],
    );
    let result = report(&summary);
    let [pin] = rows(result, "pins") else { panic!("{result:?}") };
    let [first, repaired] = rows(result, "blame") else { panic!("{result:?}") };
    assert_eq!(pin.get("verify_round"), first.get("verify_round"));
    assert_eq!(get_u64(pin, "lo"), Some(source.find("legacy::f").unwrap() as u64));
    assert!(rows(repaired, "refutations").is_empty());
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains("+namespace acme {") && !patch.contains("+namespace acme { int f"),
        "{patch}"
    );

    // Prove we used the placement lane. Only the strict survey carries
    // the cover records attesting the original input.
    let store_path = root.join("store");
    let plan = Digest::from_hex(get_str(&summary, "plan").unwrap()).unwrap();
    let basis = BasisRoot::from_bytes(&fs::read(store_path.join("basis.1")).unwrap()).unwrap();
    let [observer] = basis.observers.as_slice() else { panic!("expected one reader") };
    let store = Store::open(&store_path, Access::Shared).unwrap();
    let shard = |round| {
        let bytes = store.read_shard(&plan, Phase::Map, round, observer).unwrap().unwrap();
        slip_model::Shard::from_bytes(&bytes).unwrap()
    };
    let qualified = shard(1 << 61);
    assert_eq!(qualified.facts, shard(1).facts);
    assert!(qualified.made_by.unwrap().cover_records.is_none());
    assert!(shard(0).made_by.unwrap().cover_records.is_some());
}

#[test]
fn wp465_cut_reader_retries_the_same_image_once_before_withdrawal() {
    let root = test_root("wp465-cut-reader");
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    // Moving both definitions removes legacy. Stop at the first error in
    // the read-only header, where there is no choice to repair.
    fs::write(
        src.join("m.cpp"),
        "namespace legacy { int f(int) { return 2; } }\n\
         namespace legacy { int spare() { return 4; } }\n\
         #include \"dep/d.h\"\n",
    )
    .unwrap();
    fs::write(dep.join("d.h"), "int a = legacy::f(1);\n").unwrap();
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &["m.cpp"]);
    let command = fs::read_to_string(&db).unwrap();
    fs::write(&db, command.replace("\"-c\"", "\"-Wfatal-errors\", \"-c\"")).unwrap();
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--judge-rounds",
        "4",
        "--site-ladders",
    ]);
    let summary_path = root.join("summary.json");
    for (flag, path) in [
        ("--db", db),
        ("--owned", src.clone()),
        ("--readonly", dep),
        ("--store", root.join("store")),
        ("--summary", summary_path.clone()),
        ("--relative-to", src),
        ("--patch", root.join("final.patch")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let summary = json::parse(&fs::read(summary_path).unwrap()).unwrap();
    let result = report(&summary);
    assert_eq!(get_u64(result, "judge_rounds"), Some(2));
    assert_eq!(get_u64(result, "step_back_rounds"), Some(0));
    assert_eq!(result.get("terminal_verify_round"), Some(&Value::Null));
    assert!(rows(result, "pins").is_empty());
    let [first, retry, recheck] = rows(result, "blame") else { panic!("{result:?}") };
    let stopped = rows(first, "no_verdict");
    assert_eq!(stopped.len(), 1);
    assert_eq!(rows(retry, "no_verdict"), stopped);
    for pass in [first, retry] {
        assert_eq!(get_u64(pass, "sites_refuted"), Some(0));
        assert_eq!(get_u64(pass, "units_refuted"), Some(0));
    }
    assert_ne!(first.get("verify_round"), retry.get("verify_round"));
    assert_eq!(first.get("overlay"), retry.get("overlay"));
    let withdrawal = result.get("withdrawal").unwrap();
    assert_eq!(rows(withdrawal, "readers"), stopped);
    let [event] = rows(withdrawal, "events") else { panic!("{withdrawal:?}") };
    assert_eq!(event.get("verify_round"), retry.get("verify_round"));
    let [round] = rows(withdrawal, "recheck_rounds") else { panic!("{withdrawal:?}") };
    assert_eq!(recheck.get("verify_round"), Some(round));
    assert_ne!(recheck.get("overlay"), retry.get("overlay"));
    assert!(rows(recheck, "no_verdict").is_empty());
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}

// WP-509 tries a stringized write on the first image. A discarded
// paste preserves the old hard-pin trigger without changing the call.
pub(super) fn paste_trigger(source: &str) -> String {
    source.replace(
        "#define XX(x) (#x, x)",
        "#define DISCARD_PASTE(...)\n#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)",
    )
}

fn check_unpasted(summary: &Value, counts: &[(u64, u64)], pins: usize, movers: u64) {
    let ladder = report(summary);
    let judgments = rows(ladder, "blame");
    let observed: Vec<_> = judgments
        .iter()
        .map(|j| (get_u64(j, "sites_refuted").unwrap(), get_u64(j, "units_refuted").unwrap()))
        .collect();
    assert_eq!(observed, counts);
    assert_eq!(rows(ladder, "pins").len(), pins);
    let stop = if movers == 0 { "base_verified" } else { "refusal_free" };
    assert_eq!(get_str(summary, "stop_reason"), Some(stop));
    assert_eq!(get_u64(summary.get("stayer_census").unwrap(), "movers"), Some(movers));
    let gate = rows(summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert_eq!(gate.get("verify_round"), judgments.last().unwrap().get("verify_round"));
    assert!(rows(gate, "rejected").is_empty());
    assert_eq!(get_u64(gate, "unverified"), Some(0));
}

const UNIT_AFTER_SITE_PIN: &str = r#"const char* f(int) { return "a"; }
namespace legacy { int f(int) { return 2; } }
namespace legacy { int h(int) { return 0; } }
#define CALL(x) (#x, x)
namespace legacy { int g() { return h(CALL(f(1))); } }
#define XX(x) (#x, x)
int a() { return XX(legacy::f(1)); }
"#;

#[test]
fn wp468_unit_pin_alone_counts_as_a_step_back_round() {
    // Paste both uses. Otherwise the fresh map qualifies the second call.
    let pasted = paste_trigger(UNIT_AFTER_SITE_PIN).replace(
        "#define CALL(x) (#x, x)",
        "#define DISCARD_PASTE(...)\n#define CALL(x) (#x, DISCARD_PASTE(prefix_ ## x) x)",
    );
    let root = test_root("wp468-unit-pin");
    // Give the same unit diagnostic as the terminal case below a choosing round.
    let summary = run_with_options(&root, "2", &pasted, "", &[], PIN_OPTIONS);
    let result = report(&summary);
    let [first, second, ..] = rows(result, "blame") else { panic!("{result:?}") };
    assert_eq!(get_u64(first, "sites_refuted"), Some(1));
    assert_eq!(get_u64(second, "sites_refuted"), Some(0));
    assert_eq!(get_u64(second, "units_refuted"), Some(1));
    let [unit] = rows(second, "refutations") else { panic!("{second:?}") };
    assert_eq!(get_str(unit, "reason"), Some("diagnostic"));
    assert_eq!(get_str(unit, "blame"), Some("unit"));
    let [site_pin, unit_pin] = rows(result, "pins") else { panic!("{result:?}") };
    assert_eq!(site_pin.get("verify_round"), first.get("verify_round"));
    assert_eq!(unit_pin.get("verify_round"), second.get("verify_round"));
    assert_eq!(unit_pin.get("unit"), Some(&Value::Bool(true)));
    assert_eq!(unit_pin.get("key"), unit.get("target"));
    assert_eq!(get_u64(result, "step_back_rounds"), Some(2));
    assert_eq!(
        get_str(unit.get("evidence").unwrap(), "message"),
        Some("no matching function for call to 'h'")
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    let [g] = rows(result.get("withdrawal").unwrap(), "entities") else { panic!("{result:?}") };
    let stay = fs::read_to_string(root.join("store/stay-explain.3")).unwrap();
    assert!(stay.contains(&format!("S8\tverify_rejected\tlegacy::g()\t{}\t", g.as_str().unwrap())));
    assert!(
        stay.contains(&format!("S6\tpin\tlegacy::h(int)\t{}\t", get_str(unit_pin, "key").unwrap()))
    );
    wp489_stepback::pre_pinned_maps(&root, "2", &pasted, &[], "", &summary, (3, 0));
    // WP-561 known loss. The diagnostic at h was real while g moved.
    // With g withdrawn the monotone pin on h is no longer needed.
    wp489_stepback::alternate_hold(
        &root,
        "2",
        &pasted,
        g.as_str().unwrap(),
        site_pin.get("key").unwrap(),
        unit_pin.get("key").unwrap(),
    );
}

#[test]
fn wp468_unpasted_second_call_is_a_site_step() {
    let root = test_root("wp468-unpasted-unit");
    let s = run_with_options(&root, "2", UNIT_AFTER_SITE_PIN, "", &[], PIN_OPTIONS);
    check_unpasted(&s, &[(1, 0), (1, 0), (1, 0), (0, 0)], 1, 0);
    let ladder = report(&s);
    let second = &rows(ladder, "blame")[1];
    assert_eq!(rows(ladder, "pins")[0].get("verify_round"), second.get("verify_round"));
    assert_eq!(get_u64(ladder, "step_back_rounds"), Some(2));
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
}

#[test]
fn wp468_withdrawing_a_wrap_alone_is_not_a_step_back_round() {
    wrap_pin(true);
}

#[test]
fn wp468_unpasted_wrap_is_retried_before_the_pin() {
    wrap_pin(false);
}

fn wrap_pin(pasted: bool) {
    let root = test_root(if pasted { "wp468-withdraw-wrap" } else { "wp468-unpasted-wrap" });
    // A conflict with acme::S requests a wrap. A separate reader already
    // needs S pinned for its stringized use. Replanning discards the
    // tentative wrap in the same step that settles the stringized pin.
    let header = "namespace legacy {
struct S { int get() const; };
inline int other(){return S{}.get();}
inline int S::get() const { return 0; }
}
";
    let src = r#"namespace acme { using S=int; }
#include "class.h"
namespace legacy { int third(){return 0;} }
int main(){return legacy::third();}
"#;
    let use_site = r#"#include "class.h"
#define XX(x) (#x, x)
int use() { return XX(sizeof(legacy::S)); }
"#;
    let twin = paste_trigger(use_site)
        .replace("## x) x)", "## x) sizeof(x))")
        .replace("XX(sizeof(legacy::S))", "XX(legacy::S)");
    let use_site = if pasted { &twin } else { use_site };
    let summary = run_with_options(
        &root,
        "3",
        src,
        "",
        &[("class.h", header), ("use.cpp", use_site)],
        &["--site-ladders"],
    );
    let result = report(&summary);
    if !pasted {
        check_unpasted(&summary, &[(3, 0), (2, 0), (0, 0)], 1, 2);
        assert_eq!(get_u64(result, "step_back_rounds"), Some(2));
        let kinds: Vec<_> =
            rows(result, "repairs").iter().map(|r| get_str(r, "kind").unwrap()).collect();
        assert_eq!(kinds, ["wrap", "no_subject", "hard_pin", "hard_pin"]);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("+inline int other(){return ::legacy::S{}.get();}"), "{patch}");
        assert!(patch.contains("+namespace acme { int third()"), "{patch}");
        return;
    }
    let [first, last] = rows(result, "blame") else { panic!("{result:?}") };
    let [pin] = rows(result, "pins") else { panic!("{result:?}") };
    let [wrap, covered, hard] = rows(result, "repairs") else { panic!("{result:?}") };
    assert_eq!(get_str(wrap, "kind"), Some("wrap"));
    assert_eq!(get_str(covered, "kind"), Some("no_subject"));
    assert_eq!(get_str(&rows(covered, "skipped")[0], "reason"), Some("covered_by_same_round_wrap"));
    assert_eq!(get_str(hard, "kind"), Some("hard_pin"));
    for item in [wrap, covered, hard, pin] {
        assert_eq!(item.get("verify_round"), first.get("verify_round"));
    }
    assert!(get_str(wrap, "path").unwrap().ends_with("class.h"));
    assert!(get_str(hard, "path").unwrap().ends_with("use.cpp"));
    assert_eq!(hard.get("lo"), pin.get("lo"));
    assert_eq!(rows(pin, "classes"), ["pasted", "stringized"].map(|s| Value::Str(s.into())));
    assert_eq!(rows(wrap, "keys"), std::slice::from_ref(pin.get("key").unwrap()));
    assert_eq!(rows(hard, "keys"), rows(wrap, "keys"));
    assert_ne!(first.get("overlay"), last.get("overlay"));
    assert!(rows(last, "refutations").is_empty());
    assert_eq!(get_u64(result, "step_back_rounds"), Some(1));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+inline int other(){return ::legacy::S{}.get();}"), "{patch}");
    assert!(patch.contains("+namespace acme { int third()"), "{patch}");
    wp489_stepback::pre_pinned_maps(
        &root,
        "3",
        src,
        &[("class.h", header), ("use.cpp", use_site)],
        "",
        &summary,
        (2, 2),
    );
}

#[test]
fn wp465_terminal_unit_refutation_cannot_add_a_pin() {
    let root = test_root("wp465-terminal-unit");
    // The pasted argument pins legacy::f in the only choosing pass.
    // Paste the second use too. Otherwise the new plan now
    // qualifies it and there is no terminal diagnostic to exercise.
    // Now g in acme finds ::f, whose result cannot be passed to h(int).
    // The candidate declaration blames a different unit at the terminal check.
    let source = r#"const char* f(int) { return "a"; }
namespace legacy { int f(int) { return 2; } }
namespace legacy { int h(int) { return 0; } }
#define DISCARD_PASTE(...)
#define CALL(x) (#x, DISCARD_PASTE(prefix_ ## x) x)
namespace legacy { int g() { return h(CALL(f(1))); } }
#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)
int a() { return XX(legacy::f(1)); }
"#;
    let summary = run_with_options(&root, "1", source, "", &[], PIN_OPTIONS);
    let result = report(&summary);
    assert_eq!(get_u64(result, "judge_rounds"), Some(1));
    let [first, terminal, recheck] = rows(result, "blame") else { panic!("{result:?}") };
    assert_eq!(get_u64(first, "sites_refuted"), Some(1));
    assert_eq!(get_u64(first, "units_refuted"), Some(0));
    assert_eq!(terminal.get("verify_round"), result.get("terminal_verify_round"));
    assert_eq!(get_u64(terminal, "sites_refuted"), Some(0));
    assert_eq!(get_u64(terminal, "units_refuted"), Some(1));
    let [unit] = rows(terminal, "refutations") else { panic!("{terminal:?}") };
    assert_eq!(get_str(unit, "reason"), Some("diagnostic"));
    assert_eq!(get_str(unit, "blame"), Some("unit"));
    assert_eq!(get_u64(&summary, "pins_added"), Some(1));
    let [pin] = rows(result, "pins") else { panic!("{result:?}") };
    assert_eq!(pin.get("verify_round"), first.get("verify_round"));
    assert_eq!(get_u64(pin, "lo"), Some(source.find("legacy::f").unwrap() as u64));
    assert_ne!(get_str(pin, "key").unwrap(), get_str(unit, "target").unwrap());
    assert!(rows(recheck, "refutations").is_empty());
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
}

/// WP-465 (X9): a terminal comparison (`pass == budget`, `choosing == false`)
/// whose unit diagnostic lands on the unit's own declaring tag must not call
/// `place_tag_repairs` or record a site refutation row at the tag site.
#[test]
fn wp465_terminal_tag_diagnostic_records_no_tag_site_refutation() {
    terminal_tag(true);
}

#[test]
fn wp465_unpasted_tag_collision_precedes_the_site_finding() {
    terminal_tag(false);
}

fn terminal_tag(pasted: bool) {
    let root = test_root(if pasted { "wp465-terminal-tag" } else { "wp465-unpasted-tag" });
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    // `-Wfatal-errors` stops pass 0 at `XX(legacy::f(1))` (pinning `f`).
    // At the terminal check (pass 1, `choosing == false`), `legacy::f` is
    // back in `legacy` so parsing reaches `template<class T> struct B`,
    // whose collision with `acme::B` blames `Unit(B)` with its caret on `B`.
    let source = "namespace legacy { int f(int) { return 2; } }\n\
#define XX(x) (#x, x)\n\
int a() { return XX(legacy::f(1)); }\n\
namespace acme { int B; }\n\
namespace legacy { template<class T> struct B { int v; }; template<> struct B<int> { int w; }; int other() { return 0; } }\n\
int main() { legacy::B<int> b{1}; return legacy::other() + b.w - 1; }\n";
    let twin = paste_trigger(source);
    let source = if pasted { &twin } else { source };
    fs::write(src.join("m.cpp"), source).unwrap();
    let db = write_cdb(&src, oracle::oracle().as_command_word(), &["m.cpp"]);
    let command = fs::read_to_string(&db).unwrap();
    fs::write(&db, command.replace("\"-c\"", "\"-Wfatal-errors\", \"-c\"")).unwrap();
    let summary_path = root.join("summary.json");
    let mut args = os(&[
        "migrate",
        "run",
        "--from",
        "legacy",
        "--to",
        "acme",
        "-j",
        "1",
        "--judge-rounds",
        "1",
        "--site-ladders",
    ]);
    for (flag, path) in [
        ("--db", db),
        ("--owned", src.clone()),
        ("--store", root.join("store")),
        ("--summary", summary_path.clone()),
        ("--relative-to", src),
        ("--patch", root.join("final.patch")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let summary = json::parse(&fs::read(summary_path).unwrap()).unwrap();
    let result = report(&summary);
    assert_eq!(get_u64(result, "judge_rounds"), Some(1));
    let [first, terminal, recheck] = rows(result, "blame") else { panic!("{result:?}") };
    if !pasted {
        check_unpasted(&summary, &[(0, 1), (1, 0), (0, 0)], 2, 0);
        assert_eq!(get_str(&rows(first, "refutations")[0], "blame"), Some("unit"));
        assert_eq!(get_str(&rows(terminal, "refutations")[0], "reason"), Some("finding"));
        assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
        return;
    }
    assert_eq!(get_u64(first, "sites_refuted"), Some(1));
    assert_eq!(terminal.get("verify_round"), result.get("terminal_verify_round"));
    assert_eq!(get_u64(terminal, "sites_refuted"), Some(0));
    assert_eq!(get_u64(terminal, "units_refuted"), Some(1));
    let [unit] = rows(terminal, "refutations") else { panic!("{terminal:?}") };
    assert_eq!(get_str(unit, "blame"), Some("unit"));
    assert_eq!(get_str(unit, "reason"), Some("diagnostic"));
    let tag_lo = source.find("struct B").unwrap() + "struct ".len();
    let tag_site = rows(result, "sites")
        .iter()
        .find(|s| get_u64(s, "lo") == Some(tag_lo as u64))
        .expect("terminal tag_diagnostics materialized tag site B");
    assert!(
        rows(tag_site, "refutations").is_empty(),
        "terminal comparison must not move unit refutation onto tag site B: {tag_site:?}"
    );
    assert!(rows(recheck, "refutations").is_empty());
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
}

// The macro stringizes an uneditable use of the primary. The split
// openings give the explicit and partial specializations separate writes.
// The dependent call keeps a closed definition set live across the repair.
const PRIMARY: &str = r"namespace legacy { template<class T> struct A {}; }
namespace legacy { template<class T> struct A<T*> {}; }
namespace legacy { template<> struct A<int*> {}; }
#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) sizeof(x))
int main() { return XX(legacy::A<char>); }
namespace legacy { int spare() { return 42; } }
namespace legacy {
template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; }
}
template<class T> int call(T t) { return legacy::pick(t); }
";

#[test]
fn wp465_primary_pin_holds_specializations_before_definition_recheck() {
    let root = test_root("wp465-primary");
    let summary = run_with_options(&root, "10", PRIMARY, "stay legacy::pick\n", &[], PIN_OPTIONS);
    let result = report(&summary);
    let pins = rows(result, "pins");
    let primary = PRIMARY.find("legacy::A").unwrap() as u64;
    let cause = pins.iter().find(|p| get_u64(p, "lo") == Some(primary)).unwrap();
    assert_eq!(get_u64(cause, "rung"), Some(0));
    assert_eq!(get_str(cause, "reason"), Some("diagnostic"));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{pins:?}");
    assert_eq!(get_u64(&summary, "judge_rounds"), Some(2));
    assert_eq!(get_u64(&summary, "pins_added"), Some(3));
    assert_eq!(pins.len(), 3);
    assert_eq!(pins.iter().filter(|p| get_str(p, "reason") == Some("same_side")).count(), 2);
    assert!(pins.iter().all(|p| p.get("verify_round") == cause.get("verify_round")));
    let [first, second] = rows(result, "blame") else { panic!("{result:?}") };
    assert_eq!(get_u64(first, "sites_refuted"), Some(1));
    assert_eq!(get_u64(second, "sites_refuted"), Some(0));
    assert!(rows(result.get("withdrawal").unwrap(), "events").is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int spare()"), "{patch}");
    assert_eq!(patch.lines().filter(|s| s.starts_with("+namespace")).count(), 1, "{patch}");
    wp343_compile_image(
        "wp465-primary",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn wp489_replanning_releases_the_neighbour_and_its_template() {
    // The first pin may reach the shared opening either directly, or
    // through A's specializations. Its neighbour can itself own an S7
    // edge in either direction. A use of spare in this file is independent.
    for (name, sibling, extra, primary_only, count) in [
        ("direct", "int next() { return 3; }", "", true, 2),
        ("direct-use", "int next() { return 3; }", "int use() { return legacy::next(); }", true, 2),
        ("tied", "int next() { return 3; }", "", false, 4),
        ("tied-use", "int next() { return 3; }", "int use() { return legacy::next(); }", false, 4),
        (
            "next-template",
            "template<class U> struct B {};",
            "namespace legacy { template<> struct B<int> {}; }",
            false,
            5,
        ),
        ("next-reverse", "template<> struct B<int> {};", "", false, 5),
    ] {
        let root = test_root(&format!("wp465-opening-{name}"));
        let prefix = if name == "next-reverse" {
            "namespace legacy { template<class U> struct B {}; }\n"
        } else {
            ""
        };
        let (decls, code) = PRIMARY.split_once("#define").unwrap();
        let before = if primary_only { decls.lines().next().unwrap() } else { decls.trim_end() };
        let before = before.strip_suffix('}').unwrap();
        let source = format!(
            "{prefix}{before}{sibling} }}\n#define{code}{extra}\nint read_spare() {{ return legacy::spare(); }}\n"
        );
        let summary =
            run_with_options(&root, "10", &source, "stay legacy::pick\n", &[], PIN_OPTIONS);
        let ladder = report(&summary);
        let pins = rows(ladder, "pins");
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{name} {pins:?}");
        let identities = if primary_only { 1 } else { 3 };
        let reset = rows(ladder, "shared_writes");
        assert_eq!(get_u64(&summary, "pins_added"), Some(identities), "{name} {pins:?}");
        assert!(reset.is_empty(), "{name}");
        assert_eq!(rows(ladder, "replans").len(), 1);
        assert_eq!(get_u64(&summary, "judge_rounds"), Some(2), "{name} {pins:?}");
        let sides = summary.get("sides").unwrap();
        assert_eq!(rows(sides, "movers").len() as u64, count - identities + 1, "{name} {sides:?}");
        assert!(pins.iter().all(|pin| rows(sides, "stayers").contains(pin.get("key").unwrap())));
        let [before, after] = rows(ladder, "blame") else { panic!("{name} {ladder:?}") };
        let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
        assert_eq!(get_u64(gate, "unverified"), Some(0), "{name} {gate:?}");
        assert_ne!(before.get("overlay"), after.get("overlay"));
        assert_eq!(gate.get("verify_round"), after.get("verify_round"));
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("+namespace acme { int spare()"), "{name} {patch}");
        assert!(patch.contains("+int read_spare() { return acme::spare(); }"), "{name} {patch}");
        assert_eq!(
            patch.lines().filter(|s| s.starts_with("+namespace")).count() as u64,
            count - identities + 1,
            "{name} {patch}"
        );
    }
}

#[test]
fn wp465_shared_name_holds_members_from_both_readers() {
    let root = test_root("wp465-cross-reader");
    let main = r#"#include "t.h"
#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) sizeof(x))
int main() { return XX(legacy::A<char>); }
"#;
    let header = r"namespace legacy { template<class T> struct A {}; }
namespace legacy { template<class T> struct A<T*> {}; }
namespace legacy {
#ifndef SECOND
template<> struct A<int*> {};
#else
inline int next() { return 3; }
#endif
}
namespace legacy { inline int spare() { return 42; } }
namespace legacy {
template<class T> int pick(T t) { return int(t); }
inline int pick(int t) { return t; }
}
template<class T> int call(T t) { return legacy::pick(t); }
";
    let second = r#"#define SECOND
#include "t.h"
int ok() { return legacy::spare(); }
int use() { return legacy::next(); }
"#;
    let summary = wp489_stepback::cross_reader(&root, main, header, second);
    let ladder = report(&summary);
    let pins = rows(ladder, "pins");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{pins:?}");
    assert_eq!(get_u64(&summary, "judge_rounds"), Some(2));
    assert_eq!(pins.len(), 3);
    assert_eq!(pins.iter().filter(|p| get_str(p, "reason") == Some("same_side")).count(), 2);
    assert!(rows(ladder, "shared_writes").is_empty());
    assert_eq!(rows(ladder, "replans").len(), 1);
    assert_eq!(rows(summary.get("sides").unwrap(), "movers").len(), 1);
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(get_u64(gate, "unverified"), Some(0));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { inline int spare()"), "{patch}");
    assert!(patch.contains("+int ok() { return acme::spare(); }"), "{patch}");
    assert!(!patch.contains("+int use()"), "{patch}");
    wp343_compile_image(
        "wp465-cross-reader",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp"],
        &patch,
    );
}

const TRAITS_HEADER: &str = "template<class T> struct packed_endian_specific_integral {};
namespace legacy { namespace yaml {
template<class T, class Enable = void> struct ScalarTraits {};
} }
namespace legacy { namespace yaml {
template<> struct ScalarTraits<bool> { static void output(bool); };
} }
namespace legacy { namespace yaml {
template<class T> struct ScalarTraits<packed_endian_specific_integral<T>> {};
} }
";
// Preserve the unedited member case when WP-471 can respell a plain
// declarator. The file-text twin below exercises the directive failure.
const TRAITS_MACRO_MEMBER: &str = r#"#include "traits.h"
using namespace legacy;
using namespace yaml;
#define MEMBER(x) x
void MEMBER(ScalarTraits<bool>)::output(bool) {}

namespace legacy {
template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; }
}
template<class T> int call(T t) { return legacy::pick(t); }
"#;

// WP-500 takes over these directive diagnostics. WP-471 already fixes
// the member's declarator, so it cannot earn a pin in the meantime.
#[test]
fn wp471_plain_member_leaves_only_the_two_directive_errors() {
    for separate in [false, true] {
        let root = test_root(if separate { "wp471-plain-two" } else { "wp471-plain-one" });
        let source = TRAITS_MACRO_MEMBER.replace(
            "#define MEMBER(x) x\nvoid MEMBER(ScalarTraits<bool>)",
            "void ScalarTraits<bool>",
        );
        let spare = "namespace legacy { int spare() { return 42; } }\n";
        let mut files = vec![("traits.h", TRAITS_HEADER)];
        let source = if separate {
            files.push(("spare.cpp", spare));
            source
        } else {
            source.replace("output(bool) {}\n", &format!("output(bool) {{}}\n{spare}"))
        };
        let summary = run_with_options(
            &root,
            "10",
            &source,
            "stay legacy::pick\n",
            &files,
            &["--site-ladders"],
        );
        let ladder = report(&summary);
        let [first, split, last] = rows(ladder, "blame") else {
            panic!("expected a split and its repair")
        };
        let failures = rows(first, "refutations");
        assert_eq!(failures.len(), 2);
        assert!(
            failures.iter().all(|r| get_str(r.get("evidence").unwrap(), "message")
                == Some("expected namespace name"))
        );
        assert!(rows(ladder, "pins").is_empty());
        assert!(rows(ladder, "replans").is_empty());
        assert!(rows(ladder.get("withdrawal").unwrap(), "readers").is_empty());
        assert_eq!(rows(split, "refutations").len(), 2);
        assert_eq!(get_u64(ladder, "guard_count"), Some(1));
        assert!(rows(last, "refutations").is_empty());
        assert_eq!(summary.get("overlay"), last.get("overlay"));
        assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
        assert_eq!(rows(summary.get("sides").unwrap(), "movers").len(), 4);
        let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
        assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
        assert!(rows(gate, "rejected").is_empty());
        assert_eq!(gate.get("verify_round"), last.get("verify_round"));
        assert_eq!(get_u64(gate, "unverified"), Some(0));
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("+namespace acme { int spare()"));
        let mut expected = vec!["+++ m.cpp"];
        if separate {
            expected.push("+++ spare.cpp");
        }
        expected.push("+++ traits.h");
        assert_eq!(patch.lines().filter(|l| l.starts_with("+++ ")).collect::<Vec<_>>(), expected);
    }
}

#[test]
fn wp465_macro_member_holds_the_partial_from_its_header() {
    // The name of the explicit specialization's member is looked up
    // through both using directives. Its unedited declarator refutes
    // the primary and the explicit specialization at that same site.
    let (source, header) = (TRAITS_MACRO_MEMBER, TRAITS_HEADER);
    let root = test_root("wp465-macro-out-of-line");
    let summary = run_with_options(
        &root,
        "10",
        source,
        "stay legacy::pick\n",
        &[("traits.h", header), ("spare.cpp", "namespace legacy { int spare() { return 42; } }\n")],
        &["--site-ladders"],
    );
    let ladder = report(&summary);
    let first = &rows(ladder, "blame")[0];
    let lo = source.find("ScalarTraits<bool>").unwrap() as u64;
    let at_member = |site: &Value| {
        get_str(site, "path").is_some_and(|path| path.ends_with("/m.cpp"))
            && get_u64(site, "lo") == Some(lo)
            && get_u64(site, "hi") == Some(lo + "ScalarTraits".len() as u64)
    };
    assert!(
        rows(first, "refutations").iter().any(|r| {
            get_str(r, "blame") == Some("unedited")
                && get_str(r, "reason") == Some("diagnostic")
                && r.get("target").is_some_and(at_member)
                && get_str(r.get("evidence").unwrap(), "message")
                    == Some("variable has incomplete type 'void'")
        }),
        "{first:?}"
    );
    let pins = rows(ladder, "pins");
    assert_eq!(
        pins.iter()
            .filter(|pin| at_member(pin)
                && get_u64(pin, "rung") == Some(0)
                && get_str(pin, "reason") == Some("diagnostic"))
            .count(),
        2
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{pins:?}");
    assert_eq!(pins.len(), 3);
    assert!(pins.iter().any(|pin| {
        get_str(pin, "reason") == Some("same_side") && pin.get("unit") == Some(&Value::Bool(true))
    }));
    assert!(pins.iter().all(|pin| pin.get("verify_round") == first.get("verify_round")));
    let sides = summary.get("sides").unwrap();
    assert!(pins.iter().all(|pin| rows(sides, "stayers").contains(pin.get("key").unwrap())));
    assert_eq!(rows(sides, "movers").len(), 1);
    let [_, after] = rows(ladder, "blame") else { panic!("{ladder:?}") };
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("verify_round"), after.get("verify_round"));
    assert_eq!(get_u64(gate, "unverified"), Some(0));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int spare()"), "{patch}");
    assert!(
        patch.contains("+using namespace legacy; namespace acme { } using namespace ::acme;"),
        "{patch}"
    );
    assert!(patch.contains("+using namespace ::legacy::yaml;"), "{patch}");
    assert_eq!(
        patch.lines().filter(|s| s.starts_with("+++")).collect::<Vec<_>>(),
        ["+++ m.cpp", "+++ spare.cpp"],
        "{patch}"
    );
    wp343_compile_image(
        "wp465-macro-out-of-line",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "spare.cpp"],
        &patch,
    );
}

const TRAITS_MEMBER: &str = r#"#include "traits.h"
using namespace legacy;
using namespace yaml;
void ScalarTraits<bool>::output(bool) {}

namespace legacy {
template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; }
}
template<class T> int call(T t) { return legacy::pick(t); }
"#;

#[test]
fn wp465_out_of_line_member_holds_the_partial_from_its_header() {
    // A qualified declarator is now available to the converged ladder.
    // The actual diagnostic locations are the two unedited directives.
    // Neither is a reason to pin ScalarTraits or its specializations.
    let (source, header) = (TRAITS_MEMBER, TRAITS_HEADER);
    let root = test_root("wp465-out-of-line");
    let summary = run_with_options(
        &root,
        "10",
        source,
        "stay legacy::pick\n",
        &[("traits.h", header), ("spare.cpp", "namespace legacy { int spare() { return 42; } }\n")],
        &["--site-ladders"],
    );
    let ladder = report(&summary);
    let [first, split, after] = rows(ladder, "blame") else {
        panic!("expected two directive trials")
    };
    let rejected = rows(first, "refutations");
    assert_eq!(rejected.len(), 2);
    for name in ["legacy", "yaml"] {
        let lo = source.find(&format!("namespace {name};")).unwrap() as u64 + 10;
        assert!(rejected.iter().any(|r| {
            let at = r.get("target").unwrap();
            get_str(r, "blame") == Some("unedited")
                && get_str(r, "reason") == Some("diagnostic")
                && get_str(at, "path").is_some_and(|path| path.ends_with("/m.cpp"))
                && get_u64(at, "lo") == Some(lo)
                && get_u64(at, "hi") == Some(lo + name.len() as u64)
                && get_str(r.get("evidence").unwrap(), "message") == Some("expected namespace name")
        }));
    }
    let [left, right] = rows(split, "refutations") else { panic!("expected an R1 split") };
    assert_eq!(left.get("target"), right.get("target"));
    assert_eq!(
        get_u64(left.get("target").unwrap(), "lo"),
        Some(source.find("legacy;").unwrap() as u64)
    );
    assert!(rows(after, "refutations").is_empty());
    assert!(rows(ladder, "pins").is_empty());
    assert!(rows(ladder, "replans").is_empty());
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(ladder, "guard_count"), Some(1));
    let [guard] = rows(ladder, "guards") else { panic!("missing guard") };
    assert_eq!(get_str(guard, "namespace"), Some("legacy"));
    assert!(get_str(guard, "file").unwrap().ends_with("/m.cpp"));
    assert_eq!(get_str(guard, "directive").unwrap().len(), 64);
    assert_eq!(get_u64(guard, "lo"), Some(source.find("legacy;").unwrap() as u64));
    assert_eq!(rows(summary.get("sides").unwrap(), "movers").len(), 4);
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert!(rows(gate, "rejected").is_empty());
    assert_eq!(gate.get("verify_round"), after.get("verify_round"));
    assert_eq!(get_u64(gate, "unverified"), Some(0));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int spare()"), "{patch}");
    assert!(
        patch.contains("+using namespace ::acme; namespace legacy { } using namespace ::legacy;"),
        "{patch}"
    );
    assert!(patch.contains("+using namespace ::acme::yaml;"), "{patch}");
    assert_eq!(
        patch.lines().filter(|s| s.starts_with("+++")).collect::<Vec<_>>(),
        ["+++ m.cpp", "+++ spare.cpp", "+++ traits.h"],
        "{patch}"
    );
    wp343_compile_image(
        "wp465-out-of-line",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "spare.cpp"],
        &patch,
    );
}

#[path = "wp489_stepback.rs"]
pub(super) mod wp489_stepback;

const MACRO_SPECIALIZATION: &str = r"namespace legacy { namespace yaml { template<class T> struct SequenceElementTraits; } }
namespace legacy { namespace yaml { template<class T> struct SequenceElementTraits<T*> {}; } }
namespace legacy { namespace yaml { template<> struct SequenceElementTraits<int> {}; } }
#define IS_SEQUENCE(TYPE) namespace legacy { namespace yaml { template<> struct SequenceElementTraits<TYPE> {}; } }
IS_SEQUENCE(bool)
namespace legacy { int spare() { return 42; } }

namespace legacy {
template<class T> int pick(T t) { return int(t); }
int pick(int t) { return t; }
}
template<class T> int call(T t) { return legacy::pick(t); }
";

#[test]
fn wp465_macro_opens_namespace_and_specializes_the_pinned_primary() {
    let root = test_root("wp465-macro-specialization");
    let source = MACRO_SPECIALIZATION;
    let summary =
        run_with_options(&root, "10", source, "stay legacy::pick\n", &[], &["--site-ladders"]);
    let ladder = report(&summary);
    // The replacement-list write moves this specialization with its primary and siblings.
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(rows(ladder, "pins").is_empty());
    let [first] = rows(ladder, "blame") else { panic!("{ladder:?}") };
    assert_eq!(get_u64(first, "sites_refuted"), Some(0));
    assert!(rows(first, "refutations").is_empty());
    let [definition] = rows(ladder, "macro_definitions") else { panic!("{ladder:?}") };
    assert_eq!(get_str(definition, "name"), Some("IS_SEQUENCE"));
    assert_eq!(get_str(definition, "reason"), Some("proposed"));
    assert_eq!(rows(definition, "invocations").len(), 1);
    let at = source
        .find("namespace legacy { namespace yaml { template<> struct SequenceElementTraits<TYPE>")
        .unwrap() as u64
        + 10;
    assert_eq!(get_u64(definition, "lo"), Some(at));
    let site = rows(ladder, "sites").iter().find(|s| get_u64(s, "lo") == Some(at)).unwrap();
    assert_eq!(get_u64(site, "rung"), Some(1));
    // The published declaration count includes the macro delivery.
    assert!(rows(ladder, "replans").is_empty());
    assert_eq!(get_u64(site, "candidates"), Some(1));
    assert_eq!(rows(summary.get("sides").unwrap(), "movers").len(), 5);
    assert_eq!(rows(summary.get("sides").unwrap(), "stayers").len(), 2);
    let census = summary.get("stayer_census").unwrap();
    for counts in [census, census.get("written_declarations").unwrap()] {
        assert_eq!(get_u64(counts, "movers"), Some(5));
        assert_eq!(get_u64(counts, "stayers"), Some(2));
    }
    let reasons = census.get("by_rule").unwrap();
    assert_eq!(get_u64(reasons, "S3:policy"), Some(2));
    assert!(reasons.get("-:include_split").is_none());
    let mut names =
        rows(census, "rows").iter().map(|row| get_str(row, "name").unwrap()).collect::<Vec<_>>();
    names.sort_unstable();
    assert_eq!(names, ["legacy::pick", "legacy::pick(int)"]);
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("verify_round"), first.get("verify_round"));
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert_eq!(get_u64(gate, "unverified"), Some(0));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let added = patch
        .lines()
        .filter_map(|line| line.strip_prefix('+'))
        .filter(|line| !line.starts_with("++"))
        .collect::<Vec<_>>();
    let expected = source
        .lines()
        .take(6)
        .filter(|line| line.contains("namespace legacy"))
        .map(|line| line.replacen("namespace legacy", "namespace acme", 1))
        .collect::<Vec<_>>();
    assert_eq!(added, expected);
    wp343_compile_image(
        "wp465-macro-specialization",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[path = "wp466_wraps.rs"]
mod wp466_wraps;

#[test]
fn wp465_shared_reset_matches_the_published_sides_and_declared_keys() {
    // Replanning after k's pin separates kv from k. Its pasted use
    // then fails in this reader, whose writes are withdrawn together.
    for (tag, spare) in [("identity", ""), ("moving", "namespace legacy { int spare; }\n")] {
        let root = test_root(&format!("wp465-shared-record-{tag}"));
        let source = format!(
            "#define PV(e) ((e) + e##v)\nnamespace legacy {{ inline int k = 1; inline int kv = 2; }}\nint main() {{ return PV(legacy::k) - 3; }}\n{spare}"
        );
        let declared = root.join("published.decl");
        let rounds = root.join("rounds");
        let summary = run_with_options(
            &root,
            "3",
            &source,
            "",
            &[],
            &[
                "--site-ladders",
                "--no-old-spelling-aliases",
                "--declared",
                declared.to_str().unwrap(),
                "--rounds-dir",
                rounds.to_str().unwrap(),
            ],
        );
        let ladder = report(&summary);
        assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{tag}");
        let [pin] = rows(ladder, "pins") else { panic!("{ladder:?}") };
        assert_eq!(rows(pin, "classes"), [Value::Str("pasted".into())]);
        assert!(rows(ladder, "shared_writes").is_empty());
        assert_eq!(get_u64(&summary, "pins_added"), Some(1));
        let [initial, reject, last] = rows(ladder, "blame") else { panic!("{ladder:?}") };
        assert_eq!(pin.get("verify_round"), initial.get("verify_round"));
        let [failure] = rows(reject, "refutations") else { panic!("{reject:?}") };
        assert_eq!(get_str(failure, "blame"), Some("unattributed"));
        assert_eq!(get_str(failure, "reason"), Some("diagnostic"));
        assert_eq!(
            get_str(failure.get("evidence").unwrap(), "message"),
            Some("no member named 'kv' in namespace 'legacy'")
        );
        let withdrawal = ladder.get("withdrawal").unwrap();
        let [event] = rows(withdrawal, "events") else { panic!("{withdrawal:?}") };
        assert_eq!(event.get("verify_round"), reject.get("verify_round"));
        assert_eq!(
            rows(event, "rejected_readers"),
            std::slice::from_ref(failure.get("reader").unwrap())
        );
        assert!(rows(last, "refutations").is_empty());
        let stay = fs::read_to_string(root.join("store/stay-explain.2")).unwrap();
        let key = |prefix: &str| {
            let row = stay.lines().find_map(|line| line.strip_prefix(prefix)).unwrap();
            Digest::from_hex(row.split_once('\t').unwrap().0).unwrap()
        };
        let k = key("S6\tpin\tlegacy::k\t");
        assert_eq!(pin.get("key"), Some(&Value::Str(k.to_string())));
        let kv = key("S8\tverify_rejected\tlegacy::kv\t");
        let extra = (!spare.is_empty()).then(|| key("S8\tverify_rejected\tlegacy::spare\t"));
        // k resets the shared opening now. Only the next map separates
        // kv and ultimately withdraws it, so the terminal tally is empty.
        let first_round = get_u64(initial, "verify_round").unwrap();
        let path = rounds.join(format!("site-ladders-{first_round}.json"));
        let first = json::parse(&fs::read(path).unwrap()).unwrap();
        assert_eq!(
            rows(first.get("site_ladders").unwrap(), "shared_writes"),
            [Value::Str(kv.to_string())]
        );
        let mut keys = vec![kv];
        keys.extend(extra);
        keys.sort_unstable();
        let encoded = |keys: &[Digest]| {
            keys.iter().map(|key| Value::Str(key.to_string())).collect::<Vec<_>>()
        };
        assert_eq!(rows(withdrawal, "entities"), encoded(&keys));
        keys.push(k);
        keys.sort_unstable();
        let decl = Declared::from_bytes(&fs::read(declared).unwrap()).unwrap();
        assert_eq!(decl.kept(), keys, "{tag}");
        let sides = summary.get("sides").unwrap();
        assert_eq!(rows(sides, "stayers"), encoded(&keys));
        assert!(rows(sides, "movers").is_empty());
        let census = summary.get("stayer_census").unwrap();
        let rules = census.get("by_rule").unwrap();
        assert_eq!(get_u64(rules, "S6:pin"), Some(1));
        assert_eq!(get_u64(rules, "S8:verify_rejected"), Some(keys.len() as u64 - 1));
        assert!(rules.get("-:shared_write").is_none());
        let round = &rows(&summary, "rounds")[0];
        for tally in [round, census, census.get("written_declarations").unwrap()] {
            assert_eq!(get_u64(tally, "stayers"), Some(keys.len() as u64));
            assert_eq!(get_u64(tally, "movers"), Some(0));
        }
        assert_eq!(round.get("publication").unwrap().get("checked"), Some(&Value::Bool(true)));
        assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
        wp489_stepback::pre_pinned_maps(&root, "3", &source, &[], "", &summary, (2, 0));
        // WP-561 known loss. Holding kv in advance avoids the reader
        // withdrawal, so spare can move. The original k pin is still needed.
        if let Some(extra) = extra {
            wp489_stepback::alternate_hold(
                &root,
                "3",
                &source,
                &kv.to_string(),
                pin.get("key").unwrap(),
                &Value::Str(extra.to_string()),
            );
        }
    }
}
