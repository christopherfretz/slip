//! Refused P0 spellings are proposals. Compare each post-image binding.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

fn check(tag: &str, class: &str, source: &str, files: &[(&str, &str)], wrong: bool, text: &str) {
    let root = test_root(tag);
    let summary = run_with_options(&root, "10", source, "", files, &["--site-ladders"]);
    let result = report(&summary);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{result:?}");
    let site = rows(result, "sites")
        .iter()
        .find(|s| rows(s, "classes").iter().any(|v| v.as_str() == Some(class)))
        .unwrap();
    assert_eq!(get_str(site, "comparison"), Some("confirmed"));
    assert_eq!(get_u64(site, "rung"), Some(if wrong { 2 } else { 1 }));
    assert_eq!(rows(site, "refutations").len(), usize::from(wrong));
    if wrong {
        assert_eq!(get_u64(&rows(site, "refutations")[0], "rung"), Some(1));
        assert_eq!(get_u64(&rows(result, "blame")[0], "sites_refuted"), Some(1));
    }
    assert!(rows(result, "pins").is_empty());
    assert!(result.get("no_candidate_by_class").unwrap().get(class).is_none());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains(text), "{patch}");
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
}

#[test]
fn wp471_refused_dependent_call_and_local_alias() {
    // The first candidate in the twin compiles and returns five.
    for wrong in [false, true] {
        let alias = if wrong { "using acme=Other;" } else { "" };
        let source = format!(
            "namespace legacy {{ template<class T> int pick(T a) {{return a;}} }}
struct Other {{ template<class T> static int pick(T) {{return 5;}} }};
template<class T> int call(T a) {{ {alias} return legacy::pick(a); }}
int main(){{return call(0);}}
"
        );
        check(
            if wrong { "wp471-alias" } else { "wp471-pick" },
            "spell_rejected",
            &source,
            &[],
            wrong,
            if wrong { "return ::acme::pick(a)" } else { "return acme::pick(a)" },
        );
    }
}

const FILES: [(&str, &str); 2] = [
    (
        "dep/ro.h",
        "namespace legacy {
namespace sys { namespace inner { inline int stays() {return 2;} } }
namespace yaml { inline int stay_yaml(){return 1;} }
}
",
    ),
    (
        "api.h",
        "#include \"dep/ro.h\"
namespace legacy {
namespace sys { namespace inner {} }
namespace yaml { struct IO { void set(int x); }; }
}
",
    ),
];

#[test]
fn wp471_refused_member_declarator_and_competing_io() {
    for wrong in [false, true] {
        let competitor = if wrong {
            "namespace bad { namespace acme { namespace yaml { struct IO {void set(int);}; } } }
using namespace bad;"
        } else {
            ""
        };
        let source = format!(
            "#include \"api.h\"
using namespace legacy;
using namespace sys::inner;
{competitor}
void yaml::IO::set(int x) {{ (void)x; }}
"
        );
        check(
            if wrong { "wp471-other-io" } else { "wp471-io" },
            "declarator_placement_unknown",
            &source,
            &FILES,
            wrong,
            if wrong { "void ::acme::yaml::IO::set" } else { "void acme::yaml::IO::set" },
        );
    }
}

#[test]
fn wp471_valid_declarator_for_a_different_class_is_refuted() {
    // The name after preprocessing is valid and defines other::yaml::IO::set.
    // Both qualified spellings would silently change the class.
    let root = test_root("wp471-macro-io");
    let source = "#include \"api.h\"
using namespace legacy;
using namespace sys::inner;
namespace other { namespace yaml { struct IO {void set(int);}; } }
#define acme other
void yaml::IO::set(int x) { (void)x; }
";
    let summary = run_with_options(&root, "10", source, "", &FILES, &["--site-ladders"]);
    let result = report(&summary);
    let site = rows(result, "sites")
        .iter()
        .find(|s| get_u64(s, "lo") == Some(source.find("yaml::IO").unwrap() as u64))
        .unwrap();
    // The wrong IO binding is still rejected. After a fresh map the
    // pinned class has no edits, so the terminal reader checks the base.
    assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"));
    // The unit finding cannot preempt either spelling vote. Only the
    // failing original spelling permits the pin that restores the class.
    let [first, second, base, confirmed] = rows(result, "blame") else { panic!() };
    let [one, two, original] = rows(site, "refutations") else { panic!("{site:?}") };
    for (rung, failure, pass) in [(1, one, first), (2, two, second)] {
        assert_eq!(get_u64(failure, "rung"), Some(rung));
        assert_eq!(get_str(failure, "reason"), Some("binding"));
        assert_eq!(failure.get("verify_round"), pass.get("verify_round"));
        assert_eq!(get_u64(pass, "units_refuted"), Some(1));
        assert!(rows(pass, "pins").is_empty());
    }
    assert_eq!(get_u64(original, "rung"), Some(0));
    assert_eq!(get_str(original, "reason"), Some("diagnostic"));
    assert_eq!(original.get("verify_round"), base.get("verify_round"));
    assert_eq!(get_str(site, "comparison"), Some("reader"));
    assert_eq!(get_u64(site, "rung"), Some(0));
    let [step] = rows(result, "replans") else { panic!("{result:?}") };
    assert_eq!(get_u64(step.get("counts").unwrap(), "declarator_placement_unknown"), Some(1));
    assert_eq!(step.get("verify_round"), base.get("verify_round"));
    let gate = rows(&summary, "rounds")[0].get("publication").unwrap();
    assert_eq!(gate.get("checked"), Some(&Value::Bool(true)));
    assert_eq!(get_u64(gate, "unverified"), Some(0));
    assert_eq!(gate.get("verify_round"), confirmed.get("verify_round"));
    assert!(rows(confirmed, "refutations").is_empty());
    assert_eq!(get_u64(base.get("pins_by_repair").unwrap(), "hard_pin"), Some(1));
    assert_eq!(get_u64(base.get("repairs").unwrap(), "hard_pin"), Some(1));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.is_empty(), "{patch}");
    wp343_compile_image(
        "wp471-macro-io",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp"],
        &patch,
    );
}

#[test]
fn wp471_merge_refutes_the_made_unit_despite_confirmed_slots() {
    let root = test_root("wp471-merge");
    let src = "namespace legacy { int hook(int x){return x;} }\nnamespace legacy { int spare(){return 0;} }\n";
    let files =
        [("b.cpp", "#include \"dep/d.h\"\n"), ("dep/d.h", "namespace acme { int hook(int); }\n")];
    let summary = run_with_options(&root, "10", src, "", &files, &["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(!patch.contains("+namespace acme { int hook"), "{patch}");
    assert!(patch.contains("+namespace acme { int spare"), "{patch}");
    let sweep = report(&summary);
    let [first, last] = rows(sweep, "blame") else { panic!("{sweep:?}") };
    assert_eq!(get_u64(first, "sites_refuted"), Some(0));
    assert_eq!(get_u64(first, "units_refuted"), Some(1));
    let [issue] = rows(first, "refutations") else { panic!() };
    assert_eq!(get_str(issue, "reason"), Some("ownership_merge"));
    let evidence = issue.get("evidence").unwrap();
    assert_eq!(get_str(evidence, "kind"), Some("merge"));
    assert_eq!(issue.get("target"), evidence.get("made_key"));
    assert_ne!(issue.get("target"), evidence.get("key"));
    assert_eq!(get_u64(evidence.get("made").unwrap(), "line"), Some(1));
    assert_eq!(get_u64(evidence.get("fixed").unwrap(), "column"), Some(22));
    assert_eq!(rows(sweep, "pins")[0].get("key"), issue.get("target"));
    let [record] = rows(&summary, "refutations") else { panic!() };
    assert_eq!(get_str(record, "cause"), Some("ownership_merge"));
    assert_eq!(record.get("pin"), issue.get("target"));
    assert_eq!(last.get("run_wide"), Some(&Value::Null));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(summary.get("stayer_census").unwrap(), "movers"), Some(1));
    wp343_compile_image(
        "wp471-merge",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp"],
        &patch,
    );
}

#[test]
fn wp471_carried_ownership_lists_the_read_only_opener_and_publishes() {
    // This read-only opener records a pending ownership cause. It has
    // no moving declaration to blame. Both commands parse successfully.
    let root = test_root("wp471-unplaced");
    let files = [
        ("b.cpp", "#define Y_H 1\n#include \"dep/d.h\"\nint user2(){return 2;}\n"),
        (
            "dep/d.h",
            "#ifdef Y_H\n#define DEP_SKIP_Y 1\n#endif\n#ifndef DEP_SKIP_Y\n#include \"missing.h\"\nnamespace depns { int off(); }\n#endif\nnamespace depns { void consume(int); }\n",
        ),
    ];
    let summary = run_with_options(
        &root,
        "10",
        "namespace legacy { int spare(){return 1;} }\n",
        "",
        &files,
        &["--site-ladders"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int spare"), "{patch}");
    assert!(get_str(&summary, "overlay").is_some());
    let [carried] = rows(&summary, "carried_pending") else { panic!("{summary:?}") };
    assert_eq!(get_u64(carried.get("place").unwrap(), "line"), Some(4));
    let gate = rounds_of(&summary).last().unwrap().get("publication").unwrap();
    assert_eq!(get_u64(gate, "unverified"), Some(1));
    let sweep = report(&summary);
    let [first] = rows(sweep, "blame") else { panic!() };
    assert_eq!(rows(first.get("run_wide").unwrap(), "reasons"), [Value::Str("ownership".into())]);
    assert_eq!(get_u64(first, "sites_refuted"), Some(0));
    assert_eq!(get_u64(first, "units_refuted"), Some(0));
    assert!(rows(first, "refutations").is_empty());
    assert!(rows(&summary, "refutations").is_empty());
    assert!(rows(sweep, "pins").is_empty());
}

#[test]
fn wp471_terminal_merge_is_unresolved_until_another_choice_is_available() {
    // The first image cannot parse the pasted call. Pinning f
    // exposes the hook merge only on the following comparison.
    let src = r"namespace legacy { int hook(int x){return x;} }
namespace legacy { int spare(){return 0;} }
namespace legacy { int f() { return 0; } }
#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)
int main() { return XX(legacy::f()); }
";
    let files =
        [("b.cpp", "#include \"dep/d.h\"\n"), ("dep/d.h", "namespace acme { int hook(int); }\n")];
    for limit in ["1", "2"] {
        let root = test_root(&format!("wp471-terminal-merge-{limit}"));
        let summary = run_with_options(
            &root,
            limit,
            src,
            "",
            &files,
            &["--site-ladders", "--no-old-spelling-aliases"],
        );
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        let passes = rows(report(&summary), "blame");
        assert_eq!(get_u64(&passes[0], "units_refuted"), Some(0));
        assert_eq!(get_u64(&passes[1], "units_refuted"), Some(1));
        let [issue] = rows(&summary, "refutations") else { panic!("{summary:?}") };
        assert_eq!(get_str(issue, "cause"), Some("ownership_merge"));
        assert_eq!(issue.get("verify_round"), passes[1].get("verify_round"));
        assert_eq!(issue.get("entity"), issue.get("made_key"));
        if limit == "1" {
            assert_eq!(passes.len(), 2);
            assert_eq!(get_str(&summary, "stop_reason"), Some("unresolved_ownership"));
            assert_eq!(get_str(&summary, "plan_state"), Some("incomplete"));
            assert_eq!(summary.get("overlay"), Some(&Value::Null));
            assert_eq!(issue.get("pin"), Some(&Value::Null));
            assert!(patch.is_empty());
        } else {
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
            assert_eq!(issue.get("pin"), issue.get("entity"));
            let terminal_pin = &rows(report(&summary), "pins")[1];
            assert_eq!(get_str(terminal_pin, "reason"), Some("terminal"));
            assert_eq!(get_str(terminal_pin, "refuted_by"), Some("ownership_merge"));
            assert_eq!(terminal_pin.get("target"), issue.get("entity"));
            fs::rename(root.join("store"), root.join("stepped")).unwrap();
            let control = run_with_options(
                &root,
                limit,
                src,
                "stay legacy::hook\nstay legacy::f\n",
                &files,
                &["--site-ladders"],
            );
            assert_eq!(get_str(&control, "stop_reason"), Some("refusal_free"));
            assert_eq!(control.get("sides"), summary.get("sides"));
            assert_eq!(fs::read_to_string(root.join("final.patch")).unwrap(), patch);
            assert!(patch.contains("+namespace acme { int spare"), "{patch}");
            assert!(!patch.contains("+namespace acme { int hook"), "{patch}");
        }
    }
}

#[test]
fn wp471_terminal_spelling_with_confirmed_readers_is_unresolved() {
    // Each command calls the intended overload, but they disagree on the
    // physical spelling's unconditional key. The first repair fixes only
    // the parse error at myfunc. The terminal comparison can now see f.
    let header = "namespace legacy { inline int f(int){return 0;} inline int f(double){return 1;} }
static int g(){return legacy::f(ARG);}
namespace legacy { inline int myfunc() { return 0; } }
#define DISCARD_PASTE(...)
#define XX(x) (#x, DISCARD_PASTE(prefix_ ## x) x)
inline int useIt() { return XX(legacy::myfunc()); }
";
    let src = "#define ARG 0\n#include \"shared.h\"\nnamespace legacy { int spare(){return 0;} }\n";
    let files = [("b.cpp", "#define ARG 1.1\n#include \"shared.h\"\n"), ("shared.h", header)];
    let root = test_root("wp471-terminal-spelling");
    let summary = run_with_options(
        &root,
        "1",
        src,
        "",
        &files,
        &["--site-ladders", "--no-old-spelling-aliases"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("unresolved_spelling"));
    assert_eq!(get_str(&summary, "plan_state"), Some("incomplete"));
    assert_eq!(summary.get("overlay"), Some(&Value::Null));
    assert!(fs::read(root.join("final.patch")).unwrap().is_empty());
    let [_, last] = rows(report(&summary), "blame") else { panic!("{summary:?}") };
    assert_eq!(rows(last.get("run_wide").unwrap(), "reasons"), [Value::Str("spelling".into())]);
    let [issue] = rows(&summary, "refutations") else { panic!("{summary:?}") };
    assert_eq!(get_str(issue, "cause"), Some("spelling"));
    assert_eq!(get_str(issue, "why"), Some("denotes_other"));
    assert_eq!(issue.get("verify_round"), last.get("verify_round"));
    let site = issue.get("site").unwrap();
    let lo = header.find("legacy::f(").unwrap() as u64;
    assert_eq!(get_u64(site, "lo"), Some(lo));
    assert_eq!(get_u64(site, "hi"), Some(lo + "legacy::f".len() as u64));
    let gate = rounds_of(&summary).last().unwrap().get("publication").unwrap();
    assert!(rows(gate, "rejected").is_empty());
}
