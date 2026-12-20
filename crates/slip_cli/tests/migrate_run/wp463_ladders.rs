//! WP-463. Real map, application and exact-overlay judge in a single plan.
use super::wp438_judge::run_with_options;
use super::*;

fn report(summary: &Value) -> &Value {
    let rounds = get_field(summary, "rounds").and_then(Value::as_array).unwrap();
    assert_eq!(rounds.len(), 1);
    let ladders = get_field(&rounds[0], "site_ladders").unwrap();
    assert_eq!(get_field(summary, "site_ladders"), Some(&Value::Bool(true)));
    assert_eq!(get_u64(summary, "judge_rounds"), get_u64(ladders, "judge_rounds"));
    ladders
}

fn rows<'a>(object: &'a Value, name: &str) -> &'a [Value] {
    get_field(object, name).and_then(Value::as_array).unwrap()
}

#[test]
fn wp463_zero_is_judged_then_pinned_without_replanning() {
    let root = test_root("wp463-zero");
    let source = r"namespace legacy { int f() { return 0; } }
#define XX(x) (#x, x)
int main() { return XX(legacy::f()); }
namespace legacy { struct S {}; int other(S) { return 1; } }
";
    let summary = run_with_options(&root, "3", source, "", &[], &["--site-ladders"]);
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

#[test]
fn wp463_former_refusals_are_sites() {
    let cases = [
        ("shadow_declined", "namespace a { inline int f(int) { return 2; } }
namespace legacy { namespace a { inline int f(int) { return 1; } } }
namespace legacy { using a::f; inline int g() { return f(1); } }
namespace z { using legacy::f; }
int main() { return z::f(1); }", "stay legacy::g\n"),
        ("linkage_identity", "namespace legacy { enum class Mode { A }; using ModeAlias = Mode; int handle(ModeAlias); inline int moves() {return 7;} }
int main() { return legacy::handle(legacy::Mode::A) - legacy::moves(); }", ""),
        ("spell_rejected", "namespace legacy { int v = 1; }
namespace n { int f() { int acme = 2; return legacy::v + acme;} }
int main() {return n::f();}", ""),
        ("tag_declares", "namespace legacy { struct S; int f(struct S *p) { return p ? 1 : 0; } }
struct S {}; int main() { return legacy::f(nullptr); }", ""),
        ("stay_not_honoured", "namespace legacy { inline int fixed() {return 1;} inline int other() {return 2;} }
int main() {return legacy::fixed();}", "stay legacy::fixed\n"),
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
            run_with_options(&root, "3", &format!("{source}\n"), policy, &[], &["--site-ladders"]);
        let result = report(&summary);
        let sites = rows(result, "sites");
        assert!(!sites.is_empty(), "{class} {summary:?}");
        assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{class} {result:?}");
        assert!(matches!(get_str(&summary, "stop_reason"), Some("base_verified" | "refusal_free")));
        assert!(get_u64(result, "judge_rounds").is_some_and(|n| (1..=3).contains(&n)));
        let pins = rows(result, "pins");
        assert_eq!(get_u64(&summary, "pins_added"), Some(pins.len() as u64));
        for pin in pins {
            if get_field(pin, "unit") == Some(&Value::Bool(true)) {
                // WP-465: the finding names the declaration of k. Its
                // unedited split overload use must not cause a second pin.
                assert_eq!(class, "found_split");
                let first = &rows(result, "blame")[0];
                assert_eq!(get_u64(first, "sites_refuted"), Some(0));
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
        if matches!(
            class,
            "linkage_identity" | "uses_disagree" | "pasted" | "found_split" | "unnamed_view"
        ) {
            assert!(
                get_field(result, "counts").and_then(|c| get_u64(c, class)).is_some_and(|n| n > 0)
            );
        }
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        wp343_compile_image(class, &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
    }
}

#[test]
fn wp463_contested_shared_header_has_no_pre_judge_pin() {
    let root = test_root("wp463-contested");
    let summary = run_with_options(
        &root,
        "3",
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
    );
    let result = report(&summary);
    assert_eq!(get_field(result, "counts").and_then(|c| get_u64(c, "contested")), Some(1));
    let shared = rows(result, "sites")
        .iter()
        .find(|s| get_str(s, "path").unwrap().ends_with("shared.h"))
        .unwrap();
    assert_eq!(get_u64(shared, "rung"), Some(0));
    let rejected = rows(shared, "refutations");
    assert_eq!(get_u64(&rejected[0], "rung"), Some(1));
    assert!(get_u64(result, "judge_rounds").unwrap() <= 3);
    for pin in rows(result, "pins") {
        assert_eq!(get_u64(pin, "rung"), Some(0));
        assert!(
            rejected.iter().any(|r| get_u64(r, "verify_round") == get_u64(pin, "verify_round"))
        );
    }
    assert_ne!(get_str(&summary, "stop_reason"), Some("refused"));
    assert!(!rows(result, "sites").is_empty());
    assert_eq!(get_u64(&summary, "pins_added"), Some(rows(result, "pins").len() as u64));
}

#[test]
fn wp465_both_diagnostics_refute_their_own_site_in_the_first_round() {
    let root = test_root("wp465-two");
    let source = r"namespace legacy { int foo() { return 0; } }
namespace legacy { int bar() { return 1; } }
#define BOTH(x) (#x, x)
int a() { return BOTH(legacy::foo()); }
int b() { return BOTH(legacy::bar()); }
namespace legacy { int independent() { return 3; } }
";
    let summary = run_with_options(&root, "3", source, "", &[], &["--site-ladders"]);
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
fn wp463_one_choice_requires_a_terminal_comparison_before_publication() {
    let root = test_root("wp463-terminal");
    let source = r"namespace legacy { int f() { return 0; } }
#define XX(x) (#x, x)
int main() { return XX(legacy::f()); }
namespace legacy { int other() { return 1; } }
";
    let summary = run_with_options(&root, "1", source, "", &[], &["--site-ladders"]);
    let result = report(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{result:?}");
    assert_eq!(get_u64(result, "judge_rounds"), Some(1));
    let terminal = get_u64(result, "terminal_verify_round").unwrap();
    let pins = rows(result, "pins");
    assert_eq!(pins.len(), 1);
    assert_ne!(get_u64(&pins[0], "verify_round"), Some(terminal));
    assert_eq!(get_u64(&pins[0], "rung"), Some(0));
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
