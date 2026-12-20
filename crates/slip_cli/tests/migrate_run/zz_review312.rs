//! Review probes for the bounded-rollback change. A gate repair (a pin or a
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
    let rounds = rounds_of(&summary);
    for (i, r) in rounds.iter().enumerate() {
        let gate = get_field(r, "publication");
        eprintln!(
            "{tag}: round {} stop={:?} frozen_added={:?} pins_added={:?} gate={:?}",
            i + 1,
            get_str(r, "stop_reason"),
            get_u64(r, "frozen_added"),
            get_u64(r, "pins_added"),
            gate
        );
    }
    eprintln!(
        "{tag}: FINAL stop={:?} plan_state={:?} overlay={:?}\n{patch}",
        get_str(&summary, "stop_reason"),
        get_str(&summary, "plan_state"),
        get_field(&summary, "overlay")
    );
    (patch, summary)
}

const MOVED: &str = "+namespace acme { int owned_fn() { return 1; }";

/// Control: the WP-361 contest fixture alone publishes its move with the
/// dropped nomination reported (the gate publishes it unverified).
#[test]
fn zz_review312_nomination_only_publishes_without_a_prior_repair() {
    let (patch, summary) = run(
        "zz312-control",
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

/// Attack: the same fixture plus an unrelated reader the first gate freezes.
/// After that repair the final image still holds a nomination-only
/// (unverified) reader, which an ordinary image may publish.
#[test]
fn zz_review312_gate_freeze_then_nomination_only_still_publishes() {
    let (patch, summary) = run(
        "zz312-attack",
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
    assert_ne!(get_str(&summary, "stop_reason"), Some("verify_rejected"), "{summary:?}");
    assert!(get_str(&summary, "overlay").is_some(), "{summary:?}");
    assert!(patch.contains(MOVED), "{patch}");
}
