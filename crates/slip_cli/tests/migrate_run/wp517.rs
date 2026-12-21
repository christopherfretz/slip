//! WP-517. A trial can be rejected even when its requester first appeared
//! in a follow-on diagnostic. Compare the published image with a policy stay.
use super::wp438_judge::run_configured;
use super::wp463_ladders::{report, rows};
use super::*;

fn ambiguous_image(reverse: bool, stay: bool) -> String {
    let root = test_root("wp517-ambiguity");
    let header = "namespace acme { int Name(double); }\n\
                  namespace legacy { inline int Name(int){return 1;} }\n\
                  namespace legacy { inline int other(){return 4;} }\n";
    let source = "#include \"def.h\"\nusing namespace legacy;\n#include \"gen.inc\"\nusing namespace acme;\n";
    let other =
        "#include \"def.h\"\nint Name(double); using namespace legacy; int result=Name(0.4);\n";
    let generated = root.join("src/gen.inc");
    let result = run_configured(
        &root,
        "5",
        source,
        if stay { "stay legacy::Name\n" } else { "" },
        &[("def.h", header), ("gen.inc", "int value=Name(42);\n"), ("third.cpp", other)],
        &["--site-ladders", "--rebuilt", generated.to_str().unwrap()],
        |db| {
            if reverse {
                write_cdb(
                    db.parent().unwrap(),
                    oracle::oracle().as_command_word(),
                    &["third.cpp", "m.cpp"],
                );
            }
        },
    );
    let ladder = report(&result);
    let blame = rows(ladder, "blame");
    if stay {
        assert!(rows(ladder, "pins").is_empty());
    } else {
        assert_eq!(get_str(&rows(ladder, "repairs")[0], "kind"), Some("old_spelling_alias"));
        assert!(rows(&blame[1], "refutations").iter().any(|r| {
            get_str(r.get("target").unwrap(), "path").is_some_and(|s| s.ends_with("/third.cpp"))
                && get_str(r.get("evidence").unwrap(), "message")
                    .is_some_and(|s| s.contains("ambiguous"))
        }));
        assert_eq!(rows(ladder, "pins").len(), 1);
        assert!((2..=5).contains(&get_u64(ladder, "judge_rounds").unwrap()));
    }
    assert!(rows(ladder, "aliases").is_empty());
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert!(rows(&result, "frozen_observers").is_empty());
    assert!(get_str(&result, "overlay").is_some());
    assert_eq!(blame.last().unwrap().get("overlay"), result.get("overlay"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { inline int other(){return 4;} }"), "{patch}");
    assert!(!patch.lines().any(|s| s.starts_with('+') && s.contains("Name")));
    wp343_compile_image(
        "wp517-ambiguity",
        &root.join("src"),
        &root.join("vfs.json"),
        &["m.cpp", "third.cpp"],
        &patch,
    );
    patch
}

pub(super) fn ambiguity(reverse: bool) {
    let expected = ambiguous_image(reverse, true);
    assert_eq!(ambiguous_image(reverse, false), expected);
}

#[test]
fn wp517_reversed_ambiguity_matches_the_pre_pinned_image() {
    ambiguity(true);
}

fn element<'a>(ladder: &'a Value, kind: &str) -> &'a Value {
    let mut found = rows(ladder, "elements").iter().filter(|e| get_str(e, "kind") == Some(kind));
    let one = found.next().unwrap_or_else(|| panic!("missing {kind} in {ladder:?}"));
    assert!(found.next().is_none(), "repeated {kind} trial in {ladder:?}");
    one
}

fn spent_at(ladder: &Value, kind: &str, lo: usize) {
    let trial = element(ladder, kind);
    let [request] = rows(trial, "requesters") else { panic!("{trial:?}") };
    let site = request.get("origin").unwrap();
    assert_eq!(get_u64(site, "lo"), Some(lo as u64));
    let passes = rows(ladder, "blame");
    assert_eq!(request.get("evidence_round"), passes[0].get("verify_round"));
    let [spent] = rows(trial, "spent_repairs") else { panic!("{trial:?}") };
    assert_eq!(get_str(spent, "kind"), Some(kind));
    assert_eq!(spent.get("origin"), Some(site));
    assert_eq!(spent.get("verify_round"), passes[1].get("verify_round"));
    assert!(get_u64(ladder, "spent_repairs").unwrap() > 0);
    assert!(rows(ladder, "pins").iter().any(|p| p.get("origin") == Some(site)), "{ladder:?}");
}

fn remainder(root: &Path, result: &Value, files: &[&str]) -> String {
    let ladder = report(result);
    let passes = rows(ladder, "blame");
    assert!((2..=5).contains(&passes.len()), "{passes:?}");
    assert_eq!(get_str(result, "stop_reason"), Some("refusal_free"));
    assert!(get_str(result, "overlay").is_some());
    let last = passes.last().unwrap();
    assert_eq!(last.get("overlay"), result.get("overlay"));
    assert!(rows(last, "refutations").is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int spare(){return 4;} }"), "{patch}");
    wp343_compile_image("wp517", &root.join("src"), &root.join("vfs.json"), files, &patch);
    patch
}

#[test]
fn wp517_rejected_forwarder_spends_the_follow_on_request() {
    let root = test_root("wp517-forwarder");
    // The missing namespace is first. The later ADL failure requests
    // the import, which brings in f(B) and changes the call from f(A).
    let src = r#"namespace legacy { namespace gone { int x; } }
using namespace legacy::gone;
namespace legacy { struct A {}; struct B : A {}; }
namespace acme { int f(legacy::B); }
namespace legacy { inline int f(A){return 1;} }
legacy::B a;
#include "gen.inc"
namespace legacy { int spare(){return 4;} }
"#;
    let generated = "int v = f(a);\n";
    let rebuilt = root.join("src/gen.inc");
    let result = wp438_judge::run_with_options(
        &root,
        "8",
        src,
        "stay legacy::A\nstay legacy::B\n",
        &[("gen.inc", generated)],
        &["--site-ladders", "--rebuilt", rebuilt.to_str().unwrap()],
    );
    let ladder = report(&result);
    let trial = element(ladder, "forwarder");
    assert_eq!(get_str(trial, "state"), Some("refuted"));
    let request = &rows(trial, "requesters")[0];
    assert_eq!(request.get("first_diagnostic"), Some(&Value::Bool(false)));
    let at = generated.find("f(a)").unwrap();
    assert!(rows(&rows(ladder, "blame")[1], "refutations").iter().any(|r| {
        get_str(r.get("evidence").unwrap(), "kind") == Some("Changed")
            && get_u64(r.get("target").unwrap(), "lo") == Some(at as u64)
    }));
    spent_at(ladder, "forwarder", at);
    assert_eq!(rows(ladder, "pins").len(), 1);
    let patch = remainder(&root, &result, &["m.cpp"]);
    assert!(!patch.contains("using ::acme::f;"));
}

fn recheck_declaration(src: &str, deps: &[(&str, &str)], kind: &str, request: &str, inside: &str) {
    let root = test_root(&format!("wp517-{kind}"));
    let result = wp438_judge::run_with_options(&root, "8", src, "", deps, &["--site-ladders"]);
    let ladder = report(&result);
    let at = src.find(inside).unwrap() as u64;
    let second = &rows(ladder, "blame")[1];
    assert!(
        rows(second, "refutations").iter().any(|r| {
            get_str(r, "reason") == Some("diagnostic")
                && get_u64(r.get("target").unwrap(), "lo") == Some(at)
        }),
        "{second:?}"
    );
    spent_at(ladder, kind, src.find(request).unwrap());
    remainder(&root, &result, &["m.cpp"]);
}

#[test]
fn wp517_diagnostic_in_wrapped_body_spends_the_wrap() {
    // S collides in acme. Reopening legacy for just S loses its T.
    let src = "namespace acme { using S=int; }
namespace legacy { struct T {}; inline int aux(){return 3;} struct S { T t; }; int other(){return 0;} }
namespace legacy { int spare(){return 4;} }
";
    recheck_declaration(src, &[], "wrap", "S {", "T t;");
}

#[test]
fn wp517_diagnostic_in_relocated_declaration_spends_co_location() {
    // The unreadable copy of T keeps its spelling. Keeping g with fx
    // separates it from T, and the next judgment rejects that declaration.
    let src = r#"#include "dep/fix.h"
#define DROP(...)
#define XX(x) DROP(prefix_ ## x) x
namespace legacy { struct T {}; inline int aux(){return 3;} }
namespace legacy { template<class A> int g(A a){ XX(T) t; return fx(a);} template int g<int>(int); }
namespace legacy { int spare(){return 4;} }
"#;
    let dep = "namespace legacy { extern \"C\" inline int fx(int x){return x;} }\n";
    recheck_declaration(src, &[("dep/fix.h", dep)], "co_location", "fx(a)", "T) t;");
}
