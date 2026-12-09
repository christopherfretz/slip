//! Pins never name a namespace, end to end (WP-378,
//! `spec/landed/migrate/WP-378.md`). A macro that opens the namespace itself and
//! explicitly instantiates a static data member (LLVM's
//! `LLVM_INSTANTIATE_REGISTRY` shape) writes names Kiln records as held by the
//! namespace: an explicit instantiation of a variable declares nothing
//! (`spec/ast.md` §18.3). Round 1 pinned that namespace beside the found units,
//! and round 2's fold stopped the run (`unit_unknown`: no members fact records a
//! namespace as a unit).
use super::*;

/// Runs `slip migrate run` (`legacy` to `acme`) over `own.h` and `a.cpp`; returns
/// the summary and the store's pins explanation of round 1.
fn wp378_run(tag: &str, own: &str, a: &str, policy: &str) -> (Value, String) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    fs::write(src.join("own.h"), own).unwrap();
    fs::write(src.join("a.cpp"), a).unwrap();
    let cdb = write_cdb(&src, oracle::oracle().as_command_word(), &["a.cpp"]);
    let path = root.join("policy");
    fs::write(&path, policy).unwrap();
    let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
    for (flag, path) in [
        ("--db", &cdb),
        ("--owned", &src),
        ("--policy", &path),
        ("--store", &root.join("store")),
        ("--declared", &root.join("declared.decl")),
        ("--vfs", &root.join("vfs.json")),
        ("--summary", &root.join("summary.json")),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert_eq!(code, 0, "{tag}: {out}\n{err}");
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!("{summary:?}") };
    for r in rounds {
        assert_eq!(get_field(r, "fold_error"), Some(&Value::Null), "{tag}: {summary:?}");
        assert_eq!(get_field(r, "fold_error_detail"), Some(&Value::Null), "{tag}: {summary:?}");
    }
    let pins = fs::read_to_string(root.join("store/pins-explain.1")).unwrap();
    (summary, pins)
}

/// The macro-body site at `INST(GR)` pins the two moving units its names find
/// (`legacy::GR`, `legacy::R`), not their holder `legacy`; round 2 folds and
/// the run completes.
#[test]
fn wp378_instantiation_in_a_macro_pins_units_and_the_run_completes() {
    let own = "#pragma once\nnamespace legacy {\n\
        template<class T> struct R { static T* h; typedef T type; typedef T node; };\n\
        struct G {};\nusing GR = R<G>;\n}\n\
        #define INST(C) namespace legacy { \\\n\
        template<class T> T* R<T>::h = nullptr; \\\n\
        template C::node* R<C::type>::h; }\n";
    let a = "#include \"own.h\"\nusing namespace legacy;\nINST(GR)\n\
        int user() { return R<G>::h ? 1 : 0; }\n";
    let (summary, pins) = wp378_run("wp378-inst", own, a, "");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    let pin_lines = pins.lines().filter(|l| l.starts_with("pin\t")).count();
    assert_eq!(pin_lines, 2, "{pins}");
    assert!(pins.contains("\tlegacy::GR\tpins=2\t"), "{pins}");
}

/// When every unit the names find stays, only the namespace holder would be
/// left: the site is refused `macro_body` with no pin and its cause counted in
/// the round record (`m4.rq.pin_none.no_unit_holder`), never a namespace key.
#[test]
fn wp378_namespace_holder_alone_is_counted_pin_none() {
    let own = "#pragma once\nnamespace legacy {\ntemplate<class T> struct R { static int h; };\n\
        template<class T> int R<T>::h = 0;\nstruct G {};\nusing GR = G;\n}\n#define GRT GR\n";
    let a = "#include \"own.h\"\nnamespace legacy { template int R<GRT>::h; }\n\
        int user() { return legacy::R<legacy::G>::h; }\n";
    let (summary, pins) = wp378_run("wp378-holder", own, a, "stay legacy::GR\n");
    assert_eq!(get_str(&summary, "stop_reason"), Some("pin_none"), "{summary:?}");
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!() };
    let rq = get_field(&rounds[0], "requalify_refusals").unwrap();
    assert_eq!(get_u64(rq, "m4.rq.pin_none.no_unit_holder"), Some(1), "{summary:?}");
    assert!(!pins.lines().any(|l| l.starts_with("pin\t")), "{pins}");
    assert!(pins.contains("\tmacro_body\tsites=1\tpin_none=1\tpins=0\t"), "{pins}");
}
