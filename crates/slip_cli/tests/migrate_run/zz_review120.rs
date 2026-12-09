//! Review probes for WP-378 (pins never name a namespace): other shapes of an
//! explicit instantiation whose names Kiln holds by a namespace.
use super::*;

fn zz_run(tag: &str, own: &str, a: &str, policy: &str) -> (Value, String) {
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
    }
    let pins = fs::read_to_string(root.join("store/pins-explain.1")).unwrap_or_default();
    for l in pins.lines().filter(|l| l.starts_with("pin\t")) {
        assert!(
            !l.split('\t').any(|f| f == "legacy" || f == "legacy::in"),
            "{tag}: a namespace pin: {l}\n{pins}"
        );
    }
    (summary, pins)
}

const ZZ_NESTED: &str = "#pragma once\nnamespace legacy { namespace in {\n\
    template<class T> struct R { static int h; };\n\
    template<class T> int R<T>::h = 0;\nstruct G {};\nusing GR = G;\n} }\n#define GRT GR\n";

/// The holder is a nested moving namespace (`legacy::in`), the found unit stays:
/// pin none with its cause counted, no fold error, no namespace pin.
#[test]
fn zz_review120_nested_namespace_holder_alone() {
    let a = "#include \"own.h\"\nnamespace legacy { namespace in { template int R<GRT>::h; } }\n\
        int user() { return legacy::in::R<legacy::in::G>::h; }\n";
    let (summary, pins) = zz_run("zz120-nested", ZZ_NESTED, a, "stay legacy::in::GR\n");
    eprintln!("{pins}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("pin_none"), "{summary:?}");
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!() };
    let rq = get_field(&rounds[0], "requalify_refusals").unwrap();
    assert_eq!(get_u64(rq, "m4.rq.pin_none.no_unit_holder"), Some(1), "{summary:?}");
}

/// The same with nothing kept by policy: the found unit (`legacy::in::GR`) is
/// completes.
#[test]
fn zz_review120_nested_namespace_holder_found_unit_pinned() {
    let a = "#include \"own.h\"\nnamespace legacy { namespace in { template int R<GRT>::h; } }\n\
        int user() { return legacy::in::R<legacy::in::G>::h; }\n";
    let (summary, pins) = zz_run("zz120-nested-free", ZZ_NESTED, a, "");
    eprintln!("{pins}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
}

/// A function template's explicit instantiation in a macro that opens the
/// namespace itself: no fold error, no namespace pin, and the run completes.
#[test]
fn zz_review120_function_instantiation_in_a_macro() {
    let own = "#pragma once\nnamespace legacy {\ntemplate<class T> int f(T*) { return 0; }\n\
        struct G { typedef G type; };\nusing GR = G;\n}\n\
        #define INSTF(C) namespace legacy { template int f<C::type>(C::type*); }\n";
    let a = "#include \"own.h\"\nusing namespace legacy;\nINSTF(GR)\n\
        int user() { G g; return f(&g); }\n";
    let (summary, pins) = zz_run("zz120-fn", own, a, "");
    eprintln!("{pins}");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
}

/// The same registry shape with the typedef kept by policy (lib/IR round 2:
/// `llvm::GCRegistry` was pinned in round 1): the site is left with the
/// namespace holder only, so its `pin none` is counted `no_unit_holder`.
#[test]
fn zz_review120_llvm_registry_shape_typedef_stays() {
    let own = "#pragma once\nnamespace legacy {\n\
        template<class T> class Registry { public: typedef T type; class node { public: node* Next; };\n\
        static node* Head; static void add_node(node* N); };\n\
        struct GCS {};\ntypedef Registry<GCS> GCRegistry;\n}\n\
        #define INSTREG(RC) \\\n  namespace legacy { \\\n\
        template<typename T> typename Registry<T>::node *Registry<T>::Head = nullptr; \\\n\
        template<typename T> void Registry<T>::add_node(typename Registry<T>::node *N) { Head = N; } \\\n\
        template RC::node *Registry<RC::type>::Head; \\\n\
        template void Registry<RC::type>::add_node(RC::node*); \\\n  }\n";
    let a = "#include \"own.h\"\nusing namespace legacy;\nINSTREG(GCRegistry)\n\
        int user() { return Registry<GCS>::Head ? 1 : 0; }\n";
    let (summary, pins) = zz_run("zz120-registry-stay", own, a, "stay legacy::GCRegistry\n");
    eprintln!("{pins}");
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!() };
    for r in rounds {
        eprintln!(
            "round {:?}: stop {:?} pin_none_by_reason {:?} requalify_refusals {:?}",
            get_u64(r, "round"),
            get_str(r, "stop_reason"),
            get_field(r, "pin_none_by_reason"),
            get_field(r, "requalify_refusals")
        );
    }
    if get_str(&summary, "stop_reason") == Some("pin_none") {
        assert!(
            rounds.iter().any(|r| get_field(r, "requalify_refusals")
                .and_then(|rq| get_u64(rq, "m4.rq.pin_none.no_unit_holder"))
                .is_some()),
            "pin_none with no named cause: {summary:?}"
        );
    }
}

const ZZ_REGISTRY: &str = "#pragma once\nnamespace legacy {\n\
    template<class T> class Registry { public: typedef T type; class node { public: node* Next; };\n\
    static node* Head; static void add_node(node* N); };\n\
    struct GCS {};\ntypedef Registry<GCS> GCRegistry;\n}\n\
    #define INSTREG(RC) \\\n  namespace legacy { \\\n\
    template<typename T> typename Registry<T>::node *Registry<T>::Head = nullptr; \\\n\
    template<typename T> void Registry<T>::add_node(typename Registry<T>::node *N) { Head = N; } \\\n\
    template RC::node *Registry<RC::type>::Head; \\\n\
    template void Registry<RC::type>::add_node(RC::node*); \\\n  }\n";

/// Mutant check: a `pin none` whose cause is not a namespace (the registry
/// shape's round 2) is never counted `m4.rq.pin_none.no_unit_holder`.
#[test]
fn zz_review120_other_pin_none_is_not_counted_no_unit_holder() {
    let a = "#include \"own.h\"\nusing namespace legacy;\nINSTREG(GCRegistry)\n\
        int user() { return Registry<GCS>::Head ? 1 : 0; }\n";
    let (summary, _) = zz_run("zz120-registry-count", ZZ_REGISTRY, a, "");
    assert_eq!(get_str(&summary, "stop_reason"), Some("pin_none"), "{summary:?}");
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!() };
    for r in rounds {
        let rq = get_field(r, "requalify_refusals").unwrap();
        assert_eq!(get_u64(rq, "m4.rq.pin_none.no_unit_holder"), None, "{summary:?}");
    }
}

/// Mutant check (RQ-11 order): when the holder, a moving namespace, is set aside
/// and the found unit stays, the by-name step (3) still runs: a moving
/// `legacy::GR` declaring the written name is pinned, no `pin none`.
#[test]
fn zz_review120_by_name_after_namespace_set_aside() {
    let own = "#pragma once\nnamespace legacy { using GR = long; namespace in {\n\
        template<class T> struct R { static int h; };\n\
        template<class T> int R<T>::h = 0;\nstruct G {};\nusing GR = G;\n} }\n#define GRT GR\n";
    let a = "#include \"own.h\"\nnamespace legacy { namespace in { template int R<GRT>::h; } }\n\
        int user() { return legacy::in::R<legacy::in::G>::h + legacy::GR(0); }\n";
    let (summary, pins) = zz_run("zz120-byname", own, a, "stay legacy::in::GR\n");
    eprintln!("{pins}");
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!() };
    let rq = get_field(&rounds[0], "requalify_refusals").unwrap();
    assert_eq!(get_u64(rq, "m4.rq.pin_none.no_unit_holder"), None, "{summary:?}");
    assert!(pins.contains("\tlegacy::GR\tpins=1\t"), "{pins}");
}
