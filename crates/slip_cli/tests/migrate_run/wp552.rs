//! The family is decided by one comparison of the complete replanned image.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

fn tier(summary: &Value) -> &Value {
    report(summary).get("judged_control").unwrap().get("retreat").unwrap()
}

fn operators(tag: &str, header: &str, cap: &str) -> (Value, String) {
    run_operators(
        tag,
        header,
        &["--judged-control", "--no-old-spelling-aliases", "--retreat-pin-cap", cap],
    )
}

fn run_operators(tag: &str, header: &str, options: &[&str]) -> (Value, String) {
    let root = test_root(tag);
    let main = r#"#include "foo.h"
namespace legacy { int spare; }
#define DROP(...)
#define XX(x) DROP(prefix_ ## x) x
int main(){return sizeof(XX(legacy::T));}
"#;
    let readers = [0, 1, 2]
        .map(|i| format!("#include \"foo.h\"\nbool check{i}(legacy::T a){{ return a == a; }}\n"));
    let s = run_with_options(
        &root,
        "12",
        main,
        "",
        &[
            ("foo.h", header),
            ("b0.cpp", &readers[0]),
            ("b1.cpp", &readers[1]),
            ("b2.cpp", &readers[2]),
        ],
        options,
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    (s, patch)
}

const OP: &str = "namespace legacy { struct T {}; }\nnamespace legacy { inline bool operator==(T,T){return true;} }\n";

fn check_two(s: &Value, patch: &str) {
    let t = tier(s);
    let [family] = rows(t, "tier2") else { panic!("{t:?}") };
    assert_eq!(get_str(family, "decision"), Some("kept"), "{t:?}");
    assert_eq!(rows(family, "keys").len(), 2);
    assert_eq!(rows(family, "keys"), rows(s.get("sides").unwrap(), "stayers"));
    assert!(rows(family, "regressed").is_empty());
    assert_eq!(get_str(s, "stop_reason"), Some("refusal_free"));
    assert!(rows(t.get("tier3").unwrap(), "readers").is_empty());
    assert!(
        patch.contains("+namespace acme { int spare; }") && !patch.contains("operator=="),
        "{patch}"
    );
}

#[test]
fn wp552_type_and_operator_stay_in_one_trial() {
    let (summary, patch) = operators("wp552-operator", OP, "2");
    check_two(&summary, &patch);
}

#[test]
fn wp552_hidden_friend_never_splits() {
    let (summary, patch) = operators(
        "wp552-friend",
        "namespace legacy { struct T {friend bool operator==(T,T){return true;}}; }\n",
        "2",
    );
    check_two(&summary, &patch);
    assert_eq!(get_u64(&summary, "judge_rounds"), Some(2));
    assert_eq!(rows(&summary, "units").len(), 4);
}

#[test]
fn wp552_hidden_friend_old_driver_is_unchanged() {
    let (summary, patch) = run_operators(
        "wp552-old-friend",
        "namespace legacy { struct T {friend bool operator==(T,T){return true;}}; }\n",
        &["--site-ladders", "--no-old-spelling-aliases"],
    );
    assert_eq!(get_u64(&summary, "judge_rounds"), Some(2));
    assert_eq!(rows(&summary, "units").len(), 4);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert!(patch.contains("+namespace acme { int spare; }") && !patch.contains("operator=="));
}

#[test]
fn wp552_decline_the_whole_family_above_cap() {
    let (summary, _) = operators("wp552-cap", OP, "1");
    let t = tier(&summary);
    let [family] = rows(t, "tier2") else { panic!("{t:?}") };
    assert_eq!(get_str(family, "decision"), Some("closure_over_cap"));
    assert_eq!(get_u64(family, "size"), Some(2));
    assert_eq!(family.get("verify_round"), Some(&Value::Null));
    assert_eq!(rows(t.get("tier3").unwrap(), "readers").len(), 1);
}

#[test]
fn wp552_relocated_declaration_grows_once_on_the_new_diagnostic() {
    let root = test_root("wp552-location");
    let src = r#"#include "dep/fix.h"
#define DROP(...)
#define XX(x) DROP(prefix_ ## x) x
namespace legacy { struct T {}; inline int aux(){return 3;} }
namespace legacy { template<class A> int g(A a){ XX(T) t; return fx(a);} template int g<int>(int); }
namespace legacy { int spare(){return 4;} }
"#;
    let dep = "namespace legacy { extern \"C\" inline int fx(int x){return x;} }\n";
    let s = run_with_options(
        &root,
        "12",
        src,
        "",
        &[("dep/fix.h", dep)],
        &["--judged-control", "--retreat-pin-cap", "2"],
    );
    let t = tier(&s);
    let [first, grown] = rows(t, "tier2") else { panic!("{t:?}") };
    assert_eq!(get_u64(first, "size"), Some(1));
    assert_eq!(get_str(first, "decision"), Some("regression"));
    assert_eq!(get_u64(grown, "size"), Some(2));
    assert_eq!(get_str(grown, "decision"), Some("kept"));
    assert_eq!(grown.get("grown"), Some(&Value::Bool(true)));
    assert_eq!(rows(s.get("sides").unwrap(), "movers").len(), 2);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(patch.len(), 467, "{patch}");
}

fn generated(tag: &str, header: &str, generated: &str, main: &str, cause: &str) {
    let root = test_root(tag);
    let rebuilt = root.join("src/gen.inc");
    let s = run_with_options(
        &root,
        "12",
        main,
        "",
        &[("def.h", header), ("gen.inc", generated)],
        &[
            "--judged-control",
            "--no-old-spelling-aliases",
            "--retreat-pin-cap",
            "8",
            "--rebuilt",
            rebuilt.to_str().unwrap(),
        ],
    );
    let t = tier(&s);
    assert!(
        rows(t, "tier2")
            .iter()
            .any(|event| rows(event, "causes").contains(&Value::Str(cause.into()))),
        "{t:?}"
    );
    assert_eq!(get_str(&s, "stop_reason"), Some("refusal_free"), "{t:?}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(
        patch.contains("+namespace acme { int spare; }") && !patch.contains("+++ gen.inc"),
        "{patch}"
    );
}

#[test]
fn wp552_generated_definition_keeps_the_enum_in_scope() {
    generated(
        "wp552-definition",
        "namespace legacy::cpu { enum Features { AES }; struct Info { int n; }; Info get(); }\nnamespace legacy { int spare; }\n",
        "legacy::cpu::Info legacy::cpu::get() { return {AES}; }\n",
        "#include \"def.h\"\n#include \"gen.inc\"\n",
        "uneditable_declaration",
    );
}

#[test]
fn wp552_generated_opening_keeps_both_parts_of_the_namespace() {
    generated(
        "wp552-opening",
        "namespace legacy::ops { using ID = unsigned; ID f(); }\nnamespace legacy { int spare; }\n",
        "namespace legacy { namespace ops { enum { first }; } }\nusing namespace legacy;\nops::ID ops::f(){return first;}\n",
        "#include \"def.h\"\n#include \"gen.inc\"\n",
        "uneditable_namespace_opening",
    );
}

#[test]
fn wp552_pin_replan_keeps_a_judge_created_directive_offer() {
    let root = test_root("wp552-replay-nomination");
    let src = root.join("src");
    let rebuilt = src.join("gen.inc");
    let s = run_with_options(
        &root,
        "20",
        "#include \"shared.h\"\nint value(){return 1;}\n",
        "",
        &[
            (
                "shared.h",
                "namespace legacy { inline int moving(){return 4;} }\nusing namespace legacy;\n",
            ),
            ("dep/anchor.h", "namespace legacy { int anchor(); }\n"),
            (
                "c.cpp",
                "#include \"dep/anchor.h\"\nnamespace acme { int pick(int); }\nint pick(int);\n#include \"shared.h\"\nint c(){return pick(1);}\n",
            ),
            (
                "def.h",
                "namespace legacy::cpu { enum Features { AES }; struct Info { int n; }; Info get(); }\nnamespace legacy { int spare; }\n",
            ),
            ("gen.inc", "legacy::cpu::Info legacy::cpu::get() { return {AES}; }\n"),
            ("b.cpp", "#include \"def.h\"\n#include \"gen.inc\"\n"),
        ],
        &[
            "--judged-control",
            "--no-old-spelling-aliases",
            "--retreat-pin-cap",
            "8",
            "--rebuilt",
            rebuilt.to_str().unwrap(),
        ],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert_eq!(get_str(&s, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_u64(&s, "namespace_anchor_count"), Some(1), "{patch}");
    assert!(rows(&s, "frozen_observers").is_empty(), "{patch}");
    let trials = rows(tier(&s), "tier2");
    assert!(!trials.is_empty());
    for trial in trials {
        assert!(rows(trial, "not_reapplied").is_empty(), "{trial:?}");
        assert!(rows(trial, "regressed").is_empty(), "{trial:?}");
    }
    assert!(
        patch.contains("+namespace acme { int spare; }") && !patch.contains("+++ gen.inc"),
        "{patch}"
    );
    wp343_compile_image(
        "wp552",
        &src,
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp", "c.cpp"],
        &patch,
    );
}

#[test]
fn wp552_pin_replan_recovers_the_accepted_follower_over_a_base_only_site() {
    // The first directive cannot be retargeted because of the later
    // read-only declaration. The second acquires a qualified spelling
    // from the judge. A pin in another reader starts a fresh map.
    let root = test_root("wp552-follower");
    let src = root.join("src");
    let rebuilt = src.join("gen.inc");
    let s = run_with_options(
        &root,
        "20",
        "#include \"x.h\"\nusing namespace legacy;\nusing namespace sub;\nvoid T::run(){}\n#include \"dep/old.h\"\n",
        "",
        &[
            ("dep/empty.h", "namespace legacy {}\n"),
            ("dep/old.h", "namespace legacy { int fixed(); }\n"),
            (
                "x.h",
                "#include \"dep/empty.h\"\nnamespace legacy { namespace sub { struct T { static void run(); }; } }\n",
            ),
            (
                "def.h",
                "namespace legacy::cpu { enum Features { AES }; struct Info { int n; }; Info get(); }\nnamespace legacy { int spare; }\n",
            ),
            ("gen.inc", "legacy::cpu::Info legacy::cpu::get() { return {AES}; }\n"),
            ("b.cpp", "#include \"def.h\"\n#include \"gen.inc\"\n"),
        ],
        &[
            "--judged-control",
            "--no-old-spelling-aliases",
            "--retreat-pin-cap",
            "8",
            "--rebuilt",
            rebuilt.to_str().unwrap(),
        ],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let t = tier(&s);
    assert_eq!(get_u64(&s, "judge_rounds"), Some(3));
    assert!(!rows(t, "tier2").is_empty());
    for trial in rows(t, "tier2") {
        assert!(rows(trial, "not_reapplied").is_empty(), "{trial:?}");
        assert!(rows(trial, "regressed").is_empty(), "{trial:?}");
        assert_eq!(get_str(trial, "decision"), Some("kept"));
    }
    assert_eq!(get_str(&s, "stop_reason"), Some("refusal_free"));
    assert!(rows(&s, "frozen_observers").is_empty());
    assert!(rows(t.get("tier3").unwrap(), "readers").is_empty());
    assert!(patch.contains("\n+using namespace ::acme::sub;\n"), "{patch}");
    assert!(
        patch.contains("+namespace acme { int spare; }") && !patch.contains("+++ gen.inc"),
        "{patch}"
    );
    wp343_compile_image(
        "wp552-follower",
        &src,
        &root.join("vfs.json"),
        &["m.cpp", "b.cpp"],
        &patch,
    );
}

#[test]
fn wp552_pin_trial_keeps_the_file_scope_pair_requested_by_rebuilt_uses() {
    // No edit of the nominee itself. The pair is a separate insertion
    // requested through a lookup route in the generated include.
    let root = test_root("wp552-file-pair");
    let src = root.join("src");
    let generated = src.join("gen.inc");
    let other = src.join("cpu.inc");
    let s = run_with_options(
        &root,
        "20",
        "#include \"t.h\"\nusing namespace legacy;\n#include \"gen.inc\"\n",
        "stay legacy::spare\n",
        &[
            (
                "t.h",
                "namespace acme { int x; }\nnamespace legacy { inline int spare(){ return 2; } }\nnamespace legacy { struct A {}; struct B {}; struct C {}; namespace sub { B f(C &); } }\n",
            ),
            ("gen.inc", "static A g(C &c) { return A(); }\nB sub::f(C &c) { A a; return B(); }\n"),
            (
                "def.h",
                "namespace legacy::cpu { enum Features { AES }; struct Info { int n; }; Info get(); }\nnamespace legacy { int moving; }\n",
            ),
            ("cpu.inc", "legacy::cpu::Info legacy::cpu::get() { return {AES}; }\n"),
            ("b.cpp", "#include \"def.h\"\n#include \"cpu.inc\"\n"),
        ],
        &[
            "--judged-control",
            "--no-old-spelling-aliases",
            "--retreat-pin-cap",
            "8",
            "--rebuilt",
            generated.to_str().unwrap(),
            "--rebuilt",
            other.to_str().unwrap(),
        ],
    );
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let t = tier(&s);
    let trials = rows(t, "tier2");
    assert!(!trials.is_empty(), "{t:?}");
    for trial in trials {
        assert!(rows(trial, "not_reapplied").is_empty(), "{trial:?}");
        assert!(rows(trial, "regressed").is_empty(), "{trial:?}");
        assert_eq!(get_str(trial, "decision"), Some("kept"));
    }
    assert_eq!(get_u64(&s, "judge_rounds"), Some(3));
    assert_eq!(get_str(&s, "stop_reason"), Some("refusal_free"));
    assert!(patch.contains("+using namespace legacy; using namespace ::acme;"), "{patch}");
    assert!(patch.contains("+namespace acme { int moving; }"), "{patch}");
    assert!(!patch.contains("+++ gen.inc") && !patch.contains("+++ cpu.inc"));
    assert!(rows(&s, "frozen_observers").is_empty());
    wp343_compile_image("wp552", &src, &root.join("vfs.json"), &["m.cpp", "b.cpp"], &patch);
}
