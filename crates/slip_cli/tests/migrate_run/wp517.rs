//! WP-517. A trial can be rejected even when its requester first appeared
//! in a follow-on diagnostic. Compare the published image with a policy stay.
use super::wp438_judge::run_configured;
use super::wp463_ladders::{report, rows};
use super::*;

fn ambiguous_image(reverse: bool, stay: bool, qualified: bool) -> String {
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
        "8",
        source,
        if stay { "stay legacy::Name\n" } else { "" },
        &[
            ("def.h", header),
            (
                "gen.inc",
                if qualified { "int value=legacy::Name(42);\n" } else { "int value=Name(42);\n" },
            ),
            ("third.cpp", other),
        ],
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
        if qualified {
            assert_eq!(rows(ladder, "pins").len(), 1);
            // The restore reuses the measured control. The hard pin
            // still needs its own comparison with both anchors replayed.
            assert_eq!(blame.len(), 6);
            assert_eq!(get_u64(ladder, "judge_rounds"), Some(5));
            let restore = blame[4].get("isolation").unwrap();
            assert_eq!(get_str(restore, "stage"), Some("restored"));
            assert_eq!(restore.get("reused_from"), blame[2].get("verify_round"));
            assert_eq!(get_u64(&result, "namespace_anchor_count"), Some(2));
            assert_eq!(get_str(element(ladder, "old_spelling_alias"), "state"), Some("refuted"));
        } else {
            // WP-537 can repair the unqualified use locally without
            // importing the overload into the other reader's scope.
            assert!(rows(ladder, "pins").is_empty());
            assert_eq!(get_str(element(ladder, "directive_pair"), "state"), Some("accepted"));
            assert_eq!(blame.len(), 6);
        }
    }
    assert!(rows(ladder, "aliases").is_empty());
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert!(rows(&result, "frozen_observers").is_empty());
    assert!(get_str(&result, "overlay").is_some());
    assert_eq!(blame.last().unwrap().get("overlay"), result.get("overlay"));
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { inline int other(){return 4;} }"), "{patch}");
    if stay {
        assert!(!patch.lines().any(|s| s.starts_with('+') && s.contains("Name")));
    } else if !qualified {
        assert!(patch.contains("+namespace acme { inline int Name(int)"));
        assert!(patch.contains("using namespace legacy; using namespace ::acme;"));
    }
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
    let expected = ambiguous_image(reverse, true, true);
    // The explicit stay never loses the old namespace. The trial does,
    // so WP-533 preserves both judged anchors across the fallback pin.
    // The declaration patch must otherwise match the stay byte for byte.
    let anchors = r#"--- m.cpp
+++ m.cpp
@@ -1,4 +1,4 @@
 #include "def.h"
-using namespace legacy;
+namespace legacy {} using namespace legacy;
 #include "gen.inc"
 using namespace acme;
--- third.cpp
+++ third.cpp
@@ -1,2 +1,2 @@
 #include "def.h"
-int Name(double); using namespace legacy; int result=Name(0.4);
+int Name(double); namespace legacy {} using namespace legacy; int result=Name(0.4);
"#;
    assert_eq!(ambiguous_image(reverse, false, true), expected + anchors);
    ambiguous_image(reverse, false, false);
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
    verified_remainder(root, result, files)
}

fn verified_remainder(root: &Path, result: &Value, files: &[&str]) -> String {
    let passes = rows(report(result), "blame");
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
    // WP-534 gives the helpful retarget its own trial. WP-533 carries
    // that acceptance through the co-location replan without a new trial.
    let passes = rows(ladder, "blame");
    assert_eq!(passes.len(), 5);
    assert_eq!(get_str(passes[2].get("isolation").unwrap(), "stage"), Some("control"));
    assert_eq!(get_str(passes[3].get("isolation").unwrap(), "stage"), Some("accepted"));
    let [solo] = rows(&passes[3], "trial_elements") else { panic!() };
    let retarget = element(ladder, "directive_retarget");
    assert_eq!(solo.get("element"), retarget.get("id"));
    assert_eq!(get_str(retarget, "state"), Some("accepted"));
    assert_eq!(get_u64(retarget, "reapplied"), Some(2));
    let [last] = rows(&passes[4], "trial_elements") else { panic!() };
    assert_eq!(last.get("element"), element(ladder, "co_location").get("id"));
    assert_eq!(get_u64(solo, "helped"), Some(1));
    assert_eq!(get_u64(solo, "harmed"), Some(0));
    let patch = verified_remainder(&root, &result, &["m.cpp"]);
    assert!(patch.contains("+namespace acme { namespace gone { int x; } }"));
    assert!(patch.contains("+using namespace ::acme::gone;"));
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

#[test]
fn wp517_two_pasting_readers_keep_one_alias_in_two_judgments() {
    let root = test_root("wp517-paste");
    let header =
        "namespace legacy { struct KnownBits { static int shl(int a,int b){return a+b;} }; }
#define DROP(...)
#define XX(x) DROP(prefix_ ## x) x
inline int twice(){return XX(legacy::KnownBits::shl(1,2));}
";
    let result = wp438_judge::run_with_options(
        &root,
        "8",
        "#include \"shared.h\"\nnamespace legacy { int spare(){return 4;} }\n",
        "",
        &[("shared.h", header), ("b.cpp", "#include \"shared.h\"\nint b(){return twice();}\n")],
        &["--site-ladders"],
    );
    let ladder = report(&result);
    assert_eq!(get_u64(ladder, "judge_rounds"), Some(2));
    assert!(rows(ladder, "pins").is_empty());
    assert_eq!(rows(ladder, "aliases").len(), 1);
    let alias = element(ladder, "old_spelling_alias");
    let [request] = rows(alias, "requesters") else { panic!("{alias:?}") };
    assert_eq!(rows(request, "readers").len(), 2);
    assert!(rows(alias, "spent_repairs").is_empty());
    let patch = remainder(&root, &result, &["m.cpp", "b.cpp"]);
    assert_eq!(patch.matches("using ::acme::KnownBits;").count(), 1);
}

fn check_shared_checkpoint(dir: &Path, pass: &Value, trial: &Value, spent: u64) {
    let round = get_u64(pass, "verify_round").unwrap();
    let stored = fs::read(dir.join(format!("site-ladders-{round}.json"))).unwrap();
    let doc = json::parse(&stored).unwrap();
    let ladder = doc.get("site_ladders").unwrap();
    let alias = element(ladder, "old_spelling_alias");
    assert_eq!(rows(alias, "requesters"), rows(trial, "requesters"));
    assert_eq!(get_u64(ladder, "spent_repairs"), Some(2 + spent));
    if spent == 0 {
        assert!(rows(alias, "spent_repairs").is_empty());
    } else {
        assert_eq!(rows(alias, "spent_repairs"), rows(trial, "spent_repairs"));
    }
}

#[test]
fn wp517_one_changed_call_spends_only_its_request_for_a_shared_alias() {
    // The two sites request the same physical insertion. Only the second
    // reader sees the resident overload. Flip the order in the rebuilt file
    // so choosing the lowest offset cannot masquerade as a binding vote.
    for bad_first in [false, true] {
        let root = test_root("wp517-shared-alias");
        let dir = root.join("rounds");
        let header = "#ifdef BAD
namespace acme { int f(int); }
#endif
namespace legacy { inline int f(long){return 4;} }
namespace legacy { inline int spare(){return 19;} }
namespace legacy { namespace Intrinsic { inline int old(){return 1;} } }
namespace legacy { namespace Intrinsic { inline int moved(){return 3;} } }
";
        let source = "#include \"def.h\"\nusing namespace legacy;\n#include \"gen.inc\"\n";
        let branch = if bad_first {
            "#ifdef BAD\nint b=f(1);\n#else\nint m=f(1L);\n#endif\n"
        } else {
            "#ifndef BAD\nint m=f(1L);\n#else\nint b=f(1);\n#endif\n"
        };
        let generated = format!("int z=Intrinsic::old();\n{branch}");
        let rebuilt = root.join("src/gen.inc");
        let result = wp438_judge::run_with_options(
            &root,
            "8",
            source,
            "stay legacy::Intrinsic::old\n",
            &[
                ("def.h", header),
                ("gen.inc", &generated),
                ("b.cpp", &format!("#define BAD\n{source}")),
            ],
            &[
                "--site-ladders",
                "--rebuilt",
                rebuilt.to_str().unwrap(),
                "--rounds-dir",
                dir.to_str().unwrap(),
            ],
        );
        let ladder = report(&result);
        let trial = element(ladder, "old_spelling_alias");
        let requests = rows(trial, "requesters");
        assert_eq!(requests.len(), 2);
        let wrong = generated.find("f(1)").unwrap() as u64;
        let good = generated.find("f(1L)").unwrap() as u64;
        for (site, reader) in [(wrong, "/b.cpp"), (good, "/m.cpp")] {
            let request = requests
                .iter()
                .find(|r| get_u64(r.get("origin").unwrap(), "lo") == Some(site))
                .unwrap();
            let observer = unit(&result, reader).get("observer").unwrap();
            assert_eq!(rows(request, "readers"), std::slice::from_ref(observer));
        }
        let passes = rows(ladder, "blame");
        // Neither source has another map edit. Both directive additions
        // must reach the image and fail before the shared alias is tried.
        assert_eq!(passes.len(), 5);
        assert_ne!(passes[0].get("overlay"), passes[1].get("overlay"));
        assert_eq!(
            rows(&passes[1], "refutations")
                .iter()
                .filter(|r| get_str(r, "reason") == Some("directive_pair"))
                .count(),
            2
        );
        check_shared_checkpoint(&dir, &passes[2], trial, 0);
        check_shared_checkpoint(&dir, &passes[3], trial, 1);
        let changed: Vec<_> = rows(&passes[3], "refutations")
            .iter()
            .filter(|r| get_str(r.get("evidence").unwrap(), "kind") == Some("Changed"))
            .collect();
        assert_eq!(changed.len(), 1);
        assert_eq!(get_u64(changed[0].get("target").unwrap(), "lo"), Some(wrong));
        let [spent] = rows(trial, "spent_repairs") else { panic!("{trial:?}") };
        assert_eq!(get_u64(spent.get("origin").unwrap(), "lo"), Some(wrong));
        let [pin] = rows(ladder, "pins") else { panic!("{ladder:?}") };
        assert_eq!(pin.get("origin"), spent.get("origin"));
        assert!(rows(ladder, "aliases").is_empty());
        assert!(rows(&result, "frozen_observers").is_empty());
        let last = passes.last().unwrap();
        assert_ne!(last.get("verify_round"), passes[3].get("verify_round"));
        assert!(rows(last, "refutations").is_empty() && rows(last, "no_verdict").is_empty());
        assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        assert!(patch.contains("+namespace acme { inline int spare()"), "{patch}");
        assert!(!patch.contains("using ::acme::f;"));
        wp343_compile_image(
            "wp517-shared",
            &root.join("src"),
            &root.join("vfs.json"),
            &["m.cpp", "b.cpp"],
            &patch,
        );
    }
}

fn directive(harm: bool, order: &[&str]) {
    let root = test_root("wp517-directive");
    let shared = "namespace legacy { inline int moving(){return 4;} }\nusing namespace legacy;\n";
    let third = if harm {
        // This reader alone can still name legacy. Its formerly unique
        // call becomes ambiguous through the trial in the shared header.
        "#include \"dep/anchor.h\"\nnamespace acme { int pick(int); }\nint pick(int);\n#include \"shared.h\"\nint c(){return pick(1);}\n"
    } else {
        "namespace acme { int resident; }\n#include \"shared.h\"\nint c(){return moving();}\n"
    };
    let declared = root.join("declared");
    let (result, output) = wp438_judge::run_with_report(
        &root,
        "8",
        "#include \"shared.h\"\nint x(){return moving();}\nnamespace legacy { int spare(){return 4;} }\n",
        "",
        &[
            ("dep/anchor.h", "namespace legacy { int anchor(); }\n"),
            ("shared.h", shared),
            ("b.cpp", "#include \"shared.h\"\nint b(){return moving();}\n"),
            ("c.cpp", third),
        ],
        &["--site-ladders", "--declared", declared.to_str().unwrap()],
        |db| {
            write_cdb(db.parent().unwrap(), oracle::oracle().as_command_word(), order);
        },
    );
    let ladder = report(&result);
    let trial = element(ladder, "directive_retarget");
    let passes = rows(ladder, "blame");
    let first = rows(&passes[0], "refutations");
    assert_eq!(first.len(), if harm { 2 } else { 3 });
    assert!(first.iter().all(|r| r.get("target") == trial.get("origin")));
    if harm {
        let patch = remainder(&root, &result, order);
        assert_eq!(passes.len(), 3);
        assert!(rows(&result, "frozen_observers").is_empty());
        assert!(rows(ladder, "pins").is_empty());
        assert!(rows(ladder.get("withdrawal").unwrap(), "events").is_empty());
        let anchor = element(ladder, "namespace_anchor");
        assert_eq!(get_str(anchor, "state"), Some("accepted"));
        assert_eq!(anchor.get("requesters"), trial.get("requesters"));
        assert_eq!(anchor.get("verify_round"), passes[1].get("verify_round"));
        let declared = Declared::from_bytes(&fs::read(declared).unwrap()).unwrap();
        let [created] = declared.created() else { panic!("missing created namespace") };
        assert!(output.contains("namespace_anchor_count=1"), "{output}");
        assert!(output.contains("shared.h:52 namespace anchor residue legacy"), "{output}");
        assert_eq!(get_u64(&result, "namespace_anchor_count"), Some(1));
        let [row] = rows(&result, "namespace_anchor_residue") else { panic!("{result:?}") };
        assert_eq!(get_str(row, "namespace"), Some("legacy"));
        assert_eq!(rows(row, "created"), [Value::Str(created.to_string())]);
        assert!(patch.contains("+namespace legacy {} using namespace legacy;"), "{patch}");
        assert!(patch.contains("+namespace acme { inline int moving()"));
        assert_eq!(patch.matches("::acme::moving()").count(), 2);
        assert!(!patch.contains("+++ c.cpp"));
        let bad = unit(&result, "/c.cpp").get("observer").unwrap();
        assert_eq!(get_str(trial, "state"), Some("reverted"));
        assert_eq!(rows(trial, "harmed_readers"), std::slice::from_ref(bad));
        assert_eq!(get_u64(trial, "helped"), Some(2));
        let [cost] = rows(&passes[1], "newly_rejected") else {
            panic!("expected the third reader")
        };
        assert_eq!(cost.get("reader"), Some(bad));
        assert_eq!(rows(cost, "elements"), std::slice::from_ref(trial.get("id").unwrap()));
        for path in ["/m.cpp", "/b.cpp"] {
            assert!(
                rows(trial, "helped_readers")
                    .contains(unit(&result, path).get("observer").unwrap())
            );
        }
        assert!(rows(&passes[1], "refutations").iter().any(|r| r.get("reader") == Some(bad) && get_str(r, "reason") == Some("diagnostic")));
        assert_eq!(rows(trial, "spent_repairs").len(), 1);
    } else {
        let patch = remainder(&root, &result, &["m.cpp", "b.cpp", "c.cpp"]);
        assert_eq!(get_str(trial, "state"), Some("accepted"));
        assert_eq!(get_u64(trial, "harmed"), Some(0));
        assert!(rows(trial, "spent_repairs").is_empty());
        assert_eq!(passes.len(), 2);
        assert!(patch.contains("+using namespace ::acme;"));
        assert_eq!(get_u64(&result, "namespace_anchor_count"), Some(0));
        assert!(rows(&result, "namespace_anchor_residue").is_empty());
        assert!(
            !rows(ladder, "elements")
                .iter()
                .any(|e| get_str(e, "kind") == Some("namespace_anchor"))
        );
        assert!(!patch.contains("namespace legacy {}"));
        assert!(output.contains("namespace_anchor_count=0"));
        assert!(!output.contains("namespace anchor residue"));
        assert!(Declared::from_bytes(&fs::read(declared).unwrap()).unwrap().created().is_empty());
    }
}

#[test]
fn wp517_shared_retarget_helps_two_readers_but_a_third_reverts_it() {
    for order in [
        ["m.cpp", "b.cpp", "c.cpp"],
        ["m.cpp", "c.cpp", "b.cpp"],
        ["b.cpp", "m.cpp", "c.cpp"],
        ["b.cpp", "c.cpp", "m.cpp"],
        ["c.cpp", "m.cpp", "b.cpp"],
        ["c.cpp", "b.cpp", "m.cpp"],
    ] {
        directive(true, &order);
    }
}

#[test]
fn wp517_shared_retarget_survives_when_every_reader_accepts() {
    directive(false, &["m.cpp", "b.cpp", "c.cpp"]);
}

// The generated reader needs one alias. Each unrelated pin fixes a
// different unqualified name in the rebuilt text. Their split must not
// drop the fresh directive findings from the same judgment.
fn split_and_pair(pin_count: usize, requests: usize, readers: usize, unused_last: bool) {
    use std::fmt::Write as _;
    let root = test_root("wp517-pin-split");
    let mut header = String::from("namespace legacy { inline int Name(int){return 1;} }\n");
    let mut generated = String::new();
    let mut files = Vec::new();
    for i in 0..pin_count {
        files.push((
            format!("p{i}.cpp"),
            format!(
                "#define P{i}\nnamespace legacy {{ struct T{i} {{}}; }}\n#include \"gen.inc\"\n"
            ),
        ));
        writeln!(
            generated,
            "#ifdef P{i}\nnamespace legacy {{ static_assert(sizeof(T{i})>0); }}\n#endif"
        )
        .unwrap();
    }
    generated += "#ifdef NAME\n";
    for i in 0..requests {
        writeln!(generated, "int v{i}=legacy::Name(42);").unwrap();
    }
    generated += "#endif\n";
    for i in 0..readers {
        writeln!(header, "namespace legacy {{ struct Other{i} {{}}; }}").unwrap();
        let ty = if unused_last && i + 1 == readers { "int".into() } else { format!("Other{i}") };
        files.push((
            format!("b{i}.cpp"),
            format!("#include \"def.h\"\nusing namespace legacy;\n{ty} obj{i};\n"),
        ));
    }
    files.push(("def.h".into(), header));
    files.push(("gen.inc".into(), generated));
    let files: Vec<_> = files.iter().map(|(p, s)| (p.as_str(), s.as_str())).collect();
    let result = wp438_judge::run_with_options(
        &root,
        "10",
        "#define NAME\n#include \"def.h\"\n#include \"gen.inc\"\n",
        "",
        &files,
        &["--site-ladders", "--rebuilt", root.join("src/gen.inc").to_str().unwrap()],
    );
    let ladder = report(&result);
    let passes = rows(ladder, "blame");
    assert_eq!(rows(&passes[0], "refutations").len(), pin_count + requests);
    assert_eq!(rows(&passes[1], "newly_rejected").len(), readers);
    assert_eq!(rows(&passes[1], "refutations").len(), 2 * readers);
    assert_eq!(get_u64(ladder, "pins_reverted"), Some(pin_count as u64));
    // WP-523. The uncharged comparison cannot approve even the alias.
    // WP-528. The directive pair depends on the alias in def.h. Until
    // its half runs, the rollback and the first half keep the retarget.
    assert_eq!(get_u64(&passes[1], "uncharged_newly_rejected"), Some(readers as u64));
    assert_eq!(passes.len(), 5);
    for (pass, stage) in passes[1..].iter().zip(["unattributed", "control", "accepted", "accepted"])
    {
        assert_eq!(get_str(pass.get("isolation").unwrap(), "stage"), Some(stage));
    }
    assert_eq!(
        passes[3].get("isolation").unwrap().get("control_overlay"),
        passes[2].get("overlay")
    );
    assert_eq!(
        passes[4].get("isolation").unwrap().get("control_overlay"),
        passes[3].get("overlay")
    );
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    for (idx, pass) in passes[2..].iter().enumerate() {
        let id = Digest::from_hex(get_str(pass, "overlay").unwrap()).unwrap();
        let overlay =
            Overlay::from_bytes(&store.read_object(Object::Overlay, &id).unwrap().unwrap())
                .unwrap();
        let post = |path: &str| {
            let f = overlay
                .files
                .iter()
                .find(|f| f.path.ends_with(path.as_bytes()))
                .unwrap_or_else(|| panic!("no edit in {path}"));
            String::from_utf8(store.read_blob(&f.post.content).unwrap().unwrap()).unwrap()
        };
        assert_eq!(post("def.h").matches("using ::acme::Name;").count(), usize::from(idx == 2));
        for i in 0..readers {
            assert_eq!(
                post(&format!("b{i}.cpp")).lines().nth(1),
                Some(if idx == 2 {
                    "using namespace legacy; using namespace ::acme;"
                } else {
                    "using namespace acme;"
                })
            );
        }
        assert!(rows(pass, "context_missing").is_empty());
    }
    assert_eq!(passes.last().unwrap().get("overlay"), result.get("overlay"));
    assert_eq!(get_str(&result, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(&result, "pins_added"), Some(pin_count as u64));
    assert!(rows(&result, "frozen_observers").is_empty());
}

#[test]
fn wp517_split_steps_all_three_directives_before_the_next_judgment() {
    split_and_pair(2, 1, 3, false);
}

#[test]
fn wp517_many_requests_share_one_alias_during_pin_rollback() {
    // Reduce the 156-request, 15-directive run, keeping one reader
    // without a dependent use and distinct movers in the others.
    split_and_pair(4, 8, 4, true);
}

#[test]
fn wp517_third_reader_changed_call_blames_the_introduction_at_its_exact_binding() {
    silent_change(true);
    silent_change(false);
}

fn silent_change(qualified: bool) {
    // Moving Name(int) strands a rebuilt caller. The repair imports
    // Name(Child) too. Third.cpp parses but switches from Name(Base)
    // to the imported overload without any diagnostic.
    let root = test_root("wp517-silent");
    let header = "struct Base {}; struct Child : Base {};
namespace acme { int Name(Child); }
namespace legacy { inline int Name(int){return 1;} }
namespace legacy { inline int anchor(){return 4;} }
";
    let third =
        "#include \"def.h\"\nint Name(Base); using namespace legacy; int result=Name(Child{});\n";
    let result = wp438_judge::run_with_options(
        &root,
        "8",
        "#include \"def.h\"\nusing namespace legacy;\n#include \"data.h\"\nusing namespace acme;\nnamespace legacy { int spare(){return 4;} }\n",
        "stay legacy::anchor\n",
        &[
            ("def.h", header),
            (
                "data.h",
                if qualified { "int value=legacy::Name(42);\n" } else { "int value=Name(42);\n" },
            ),
            ("Third.cpp", third),
        ],
        &["--site-ladders", "--rebuilt", root.join("src/data.h").to_str().unwrap()],
    );
    let ladder = report(&result);
    if !qualified {
        assert_eq!(get_str(element(ladder, "directive_pair"), "state"), Some("accepted"));
        assert_eq!(rows(ladder, "blame").len(), 2);
        assert!(rows(ladder, "pins").is_empty() && rows(ladder, "aliases").is_empty());
        let patch = remainder(&root, &result, &["m.cpp", "Third.cpp"]);
        assert!(patch.contains("using namespace legacy; using namespace ::acme;"));
        assert!(!patch.contains("+++ Third.cpp"));
        return;
    }
    let trial = element(ladder, "old_spelling_alias");
    let bad = unit(&result, "/Third.cpp").get("observer").unwrap();
    let passes = rows(ladder, "blame");
    let harm = rows(&passes[1], "refutations");
    assert!(harm.iter().all(|r| get_str(r, "reason") != Some("diagnostic")));
    let lo = third.find("Name(Child").unwrap() as u64;
    let hi = lo + 4;
    assert!(harm.iter().any(|r| {
        let Some(site) = r.get("target") else { return false };
        get_str(r, "reason") == Some("binding")
            && get_str(site, "path").is_some_and(|path| path.ends_with("/Third.cpp"))
            && get_u64(site, "lo") == Some(lo)
            && get_u64(site, "hi") == Some(hi)
    }));
    assert!(harm.iter().any(|r| {
        let Some(evidence) = r.get("evidence") else { return false };
        r.get("reader") == Some(bad)
            && get_str(evidence, "kind") == Some("Changed")
            && evidence.get("post").is_some_and(|p| {
                get_str(p, "node") == Some("CallExpr") && get_u64(p, "offset") == Some(hi)
            })
    }));
    let [cost] = rows(&passes[1], "newly_rejected") else { panic!("{passes:?}") };
    assert_eq!(cost.get("reader"), Some(bad));
    assert_eq!(rows(cost, "elements"), std::slice::from_ref(trial.get("id").unwrap()));
    assert_eq!(get_str(trial, "state"), Some("refuted"));
    // WP-516 advertises both shadows, so only the silent change in
    // Third.cpp harms this alias. The requester has no Added finding.
    let requester = unit(&result, "/m.cpp").get("observer").unwrap();
    assert_eq!(rows(trial, "harmed_readers"), std::slice::from_ref(bad));
    assert_eq!(rows(trial, "helped_readers"), std::slice::from_ref(requester));
    assert!(!harm.iter().any(|r| r.get("reader") == Some(requester)));
    let [spent] = rows(trial, "spent_repairs") else { panic!("{trial:?}") };
    assert_eq!(spent.get("verify_round"), passes[1].get("verify_round"));
    let patch = remainder(&root, &result, &["m.cpp", "Third.cpp"]);
    assert!(!patch.contains("using ::acme::Name;"));
}
