//! WP-474. A gate repair (a pin or a
//! reader freeze) must not make a later, otherwise publishable image
//! unpublishable.
use super::*;

/// The read-only part of `legacy` that stays.
const DEP: &str = "#pragma once\nnamespace legacy {\nint dep_anchor();\n\
    namespace yaml { int stays_yaml(); }\n\
    namespace sys {\nint stays_sys();\nnamespace fs { int stays_fs(); }\n}\n}\n";
const OWN_YAML: &str = "#pragma once\n#include \"dep/keep.h\"\nnamespace legacy {\nint owned_fn();\n\n\
    namespace yaml {\n\nint stays_yaml();\n\n}\n}\n";
const A: &str = "#include \"own.h\"\nusing namespace legacy;\n#include \"uses.h\"\n\
    namespace legacy { int owned_fn() { return 1; } }\n\
    int user() { return owned_fn() + dep_anchor() + stays_yaml(); }\n";
const B: &str =
    "namespace yaml { int b_yaml(); }\n#include \"uses.h\"\nint user2() { return b_yaml(); }\n";
/// A mover whose out-of-line member is defined in a read-only header: the
/// first gate rejects `u.cpp` (it does not parse) and freezes it.
const H: &str = "#pragma once\nnamespace legacy { template <class T> struct V { int get(); \
    int k() { return 2; } }; }\n#include \"dep/impl.h\"\n";
const IMPL: &str =
    "#pragma once\nnamespace legacy { template <class T> int V<T>::get() { return 1; } }\n";
const U: &str = "#include \"h.h\"\nint f() { legacy::V<int> v; return v.get() + v.k(); }\n";

fn run(tag: &str, files: &[(&str, &str)], tus: &[&str]) -> (String, Value) {
    let root = test_root(tag);
    let src = root.join("src");
    let dep = src.join("dep");
    fs::create_dir_all(&dep).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), tus);
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb.clone()),
        ("--owned", src.clone()),
        ("--readonly", dep.clone()),
        ("--store", root.join("store")),
        ("--patch", root.join("final.patch")),
        ("--vfs", root.join("vfs.json")),
        ("--declared", root.join("declared.decl")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src.clone()),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let gate = get_field(rounds_of(&summary).last().unwrap(), "publication").unwrap();
    assert!(get_u64(gate, "nomination_only").unwrap() > 0, "{gate:?}");
    assert!(get_u64(gate, "unverified").unwrap() > 0, "{gate:?}");
    (patch, summary)
}

const MOVED: &str = "+namespace acme { int owned_fn() { return 1; }";

/// Control: the WP-361 contest fixture alone publishes its move with the
/// dropped nomination reported (the gate publishes it unverified).
#[test]
fn wp474_nomination_only_publishes_without_a_prior_repair() {
    let (patch, summary) = run(
        "wp474-gate-control",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", "using namespace yaml;\n"),
            ("a.cpp", A),
            ("b.cpp", B),
        ],
        &["a.cpp", "b.cpp"],
    );
    assert!(get_str(&summary, "overlay").is_some(), "{summary:?}");
    assert!(patch.contains(MOVED), "{patch}");
}

/// The same fixture plus an unrelated reader the first gate freezes.
/// After that repair the final image still holds a nomination-only
/// (unverified) reader, which an ordinary image may publish.
#[test]
fn wp474_gate_freeze_then_nomination_only_still_publishes() {
    let (patch, summary) = run(
        "wp474-gate-attack",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", "using namespace yaml;\n"),
            ("a.cpp", A),
            ("b.cpp", B),
            ("h.h", H),
            ("dep/impl.h", IMPL),
            ("u.cpp", U),
        ],
        &["a.cpp", "b.cpp", "u.cpp"],
    );
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    let first = rounds_of(&summary).iter().find_map(|r| get_field(r, "publication")).unwrap();
    assert_eq!(get_u64(first, "frozen_added"), Some(1), "{first:?}");
    assert!(get_str(&summary, "overlay").is_some(), "{summary:?}");
    assert!(patch.contains(MOVED), "{patch}");
}

/// The macro refusal withdraws q.cpp first. If enabled, the judge can
/// certify a dependent call but cannot release the unverified image.
#[test]
fn wp474_unverified_judged_choice_cannot_finish_a_rollback() {
    nominated_after_rollback("wp474-judge-after-rollback", "4");
}

#[test]
fn wp474_ordinary_gate_withdraws_the_unverified_reader_after_rollback() {
    nominated_after_rollback("wp474-ordinary-after-rollback", "0");
}

fn nominated_after_rollback(tag: &str, judge: &str) {
    let root = test_root(tag);
    let summary = wp438_judge::run_with_options(
        &root,
        judge,
        wp438_judge::SOURCE,
        "stay legacy::s()\n",
        &[
            ("dep/keep.h", DEP),
            ("own.h", OWN_YAML),
            ("uses.h", "using namespace yaml;\n"),
            ("a.cpp", A),
            ("b.cpp", B),
            ("h.h", "#pragma once\ninline namespace legacy {\ninline int s() { return 0; }\n}\n"),
            (
                "q.cpp",
                "#include \"h.h\"\n#define CALL_S s()\nnamespace legacy {\n\
                       inline int m() { return 1; }\n}\ninline int u() { return m() + CALL_S; }\n",
            ),
        ],
        &["--max-rounds", "20"],
    );
    let rounds = rounds_of(&summary);
    let withdrawal = rounds.iter().position(|r| get_u64(r, "frozen_added") == Some(1)).unwrap();
    let gate = rounds[withdrawal + 1..].iter().find_map(|r| get_field(r, "publication")).unwrap();
    if judge != "0" {
        let judged = rounds[withdrawal + 1..]
            .iter()
            .find(|r| get_u64(r, "m4.rq.judge.passes") == Some(1))
            .unwrap();
        let pass = &judged.get("judge_passes").unwrap().as_array().unwrap()[0];
        assert_eq!(get_field(pass, "preview"), Some(&Value::Bool(false)));
        assert_eq!(get_u64(pass, "m4.rq.cert.post"), Some(1));
        assert_eq!(get_u64(judged, "m4.rq.cert.post"), Some(0));
        assert!(get_u64(gate, "verify_round").unwrap() > get_u64(pass, "verify_round").unwrap());
    }
    assert_eq!(get_u64(gate, "unverified"), Some(1));
    assert_eq!(get_u64(gate, "nomination_only"), Some(1));
    assert_eq!(get_u64(gate, "frozen_added"), Some(1));
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    assert_eq!(frozen.len(), 2);
    assert!(frozen.iter().any(|r| get_str(r, "cause") == Some("nomination_only")
        && get_str(r, "main_path").unwrap().ends_with("/a.cpp")));
    let checked = get_field(rounds.last().unwrap(), "publication").unwrap();
    assert!(get_u64(checked, "verify_round").unwrap() > get_u64(gate, "verify_round").unwrap());
    assert_eq!(get_field(checked, "checked"), Some(&Value::Bool(true)));
    for key in ["unverified", "nomination_only", "frozen_added"] {
        assert_eq!(get_u64(checked, key), Some(0));
    }
    for key in ["rejected", "no_pre_image"] {
        assert!(checked.get(key).unwrap().as_array().unwrap().is_empty());
    }
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_str(&summary, "plan_state"), Some("partial"));
    assert!(get_str(&summary, "overlay").is_some());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme::detail"), "{patch}");
    let changed: Vec<_> = patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
    assert_eq!(changed, ["m.cpp"]);
}

/// A plan-wide header-unit guard is still in force after its readers
/// freeze. The independent insertion must stay too. A replacement in a
/// different reader can still publish.
#[test]
fn wp474_nine_guard_readers_and_the_insertion_writer_stay() {
    let root = test_root("wp474-g1");
    let src = root.join("src");
    fs::create_dir_all(&src).unwrap();
    let guards: Vec<_> = (0..9).map(|i| format!("guard{i}.cppm")).collect();
    let mut tus = vec!["unit.cpp", "b.cpp"];
    for name in &guards {
        fs::write(src.join(name), "extern int untouched;\n").unwrap();
        tus.push(name);
    }
    fs::write(src.join("unit.cpp"), "namespace legacy {\nint a(){ return 1; }\nint s(){return 1;}\n}\nusing namespace legacy;\nint f(){return a()+s();}\n").unwrap();
    fs::write(src.join("b.cpp"), "namespace legacy { int spare(){return 9;} }\n").unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &tus);
    let db = fs::read_to_string(&cdb)
        .unwrap()
        .replace("\"-std=c++20\"", "\"-x\", \"c++\", \"-std=c++20\"");
    fs::write(&cdb, db).unwrap();
    fs::write(root.join("policy"), "stay legacy::s()\n").unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src),
        ("--policy", root.join("policy")),
        ("--store", root.join("store")),
        ("--patch", root.join("final.patch")),
        ("--summary", root.join("summary.json")),
        ("--vfs", root.join("vfs.json")),
    ] {
        args.extend([flag.into(), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let rounds = rounds_of(&summary);
    let reasons = get_field(&rounds[0], "pin_none_by_reason").unwrap();
    assert_eq!(get_u64(reasons, "header_units"), Some(1));
    assert_eq!(get_u64(&rounds[0], "frozen_added"), Some(10));
    let frozen = summary.get("frozen_observers").unwrap().as_array().unwrap();
    assert!(frozen.iter().all(|row| get_str(row, "cause") == Some("header_units")));
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    assert_eq!(get_str(&summary, "plan_state"), Some("partial"));
    let gate = rounds.last().unwrap().get("publication").unwrap();
    assert_eq!(get_u64(gate, "unverified"), Some(0));
    assert!(gate.get("rejected").unwrap().as_array().unwrap().is_empty());
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+namespace acme { int spare()"), "{patch}");
    assert!(!patch.contains("unit.cpp") && !patch.contains(".cppm"), "{patch}");
}
