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
/// the summary and the store's pins explanation of each round, in order.
fn wp378_run(tag: &str, own: &str, a: &str, policy: &str) -> (Value, Vec<String>) {
    wp378_run_dep(tag, own, a, None, policy)
}

/// [`wp378_run`] with `dep`, when given, written to `dep/grt.h` beside the owned
/// tree (read-only: `a.cpp` includes it as `../dep/grt.h`).
fn wp378_run_dep(
    tag: &str,
    own: &str,
    a: &str,
    dep: Option<&str>,
    policy: &str,
) -> (Value, Vec<String>) {
    let root = test_root(tag);
    let src = root.join("src");
    fs::create_dir(&src).unwrap();
    if let Some(dep) = dep {
        fs::create_dir(root.join("dep")).unwrap();
        fs::write(root.join("dep/grt.h"), dep).unwrap();
    }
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
    let pins = (1..=rounds.len())
        .map(|n| fs::read_to_string(root.join(format!("store/pins-explain.{n}"))).unwrap())
        .collect::<Vec<_>>();
    for (n, text) in pins.iter().enumerate() {
        for l in text.lines().filter(|l| l.starts_with("pin\t")) {
            assert!(
                !l.split('\t').any(|f| f == "legacy" || f == "legacy::in"),
                "{tag}: round {}: a namespace pin: {l}\n{text}",
                n + 1
            );
        }
    }
    (summary, pins)
}

/// The `pin none` cause counters of round `n` (1-based): `no_unit_holder` and
/// `units_stay`, absent as `None`.
fn wp378_none_causes(summary: &Value, n: usize) -> (Option<u64>, Option<u64>) {
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!("{summary:?}") };
    let rq = get_field(&rounds[n - 1], "requalify_refusals").unwrap();
    (get_u64(rq, "m4.rq.pin_none.no_unit_holder"), get_u64(rq, "m4.rq.pin_none.units_stay"))
}

/// The read-only header that defines `GRT` (`dep/grt.h`).
const WP378_GRT: &str = "#pragma once\n#define GRT GR\n";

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
    let pins = &pins[0];
    let pin_lines = pins.lines().filter(|l| l.starts_with("pin\t")).count();
    assert_eq!(pin_lines, 2, "{pins}");
    assert!(pins.contains("\tlegacy::GR\tpins=2\t"), "{pins}");
}

/// When every unit the names find stays, only the namespace holder would be
/// left: the site is refused `macro_body` with no pin and its cause counted in
/// the round record (`m4.rq.pin_none.no_unit_holder`), never a namespace key.
/// `GRT` is a read-only header's macro, so its body name is class X (an owned
/// macro's body is tier-2 text since WP-373, written rooted).
#[test]
fn wp378_namespace_holder_alone_is_counted_pin_none() {
    let own = "#pragma once\nnamespace legacy {\ntemplate<class T> struct R { static int h; };\n\
        template<class T> int R<T>::h = 0;\nstruct G {};\nusing GR = G;\n}\n";
    let a = "#include \"own.h\"\n#include \"../dep/grt.h\"\n\
        namespace legacy { template int R<GRT>::h; }\n\
        int user() { return legacy::R<legacy::G>::h; }\n";
    let (summary, pins) =
        wp378_run_dep("wp378-holder", own, a, Some(WP378_GRT), "stay legacy::GR\n");
    assert_eq!(get_str(&summary, "stop_reason"), Some("pin_none"), "{summary:?}");
    assert_eq!(wp378_none_causes(&summary, 1), (Some(1), None), "{summary:?}");
    let pins = &pins[0];
    assert!(!pins.lines().any(|l| l.starts_with("pin\t")), "{pins}");
    assert!(pins.contains("\tmacro_body\tsites=1\tpin_none=1\tpins=0\t"), "{pins}");
    let site: Vec<&str> = pins.lines().filter(|l| l.starts_with("site\t")).collect();
    assert_eq!(site.len(), 1, "{pins}");
    assert!(site[0].ends_with("\tpins=0\tobs=1\tmacro=true\tnone=no_unit_holder"), "{pins}");
}

/// LLVM's `LLVM_INSTANTIATE_REGISTRY`: a macro opens the namespace and
/// explicitly instantiates a class template's static members, one of them a
/// member function whose parameter type is written `RC::node` (`RC` the macro's
/// argument).
const WP378_REGISTRY: &str = "#pragma once\nnamespace legacy {\n\
    template<class T> class Registry { public: typedef T type; class node { public: node* Next; };\n\
    static node* Head; static void add_node(node* N); };\n\
    struct GCS {};\ntypedef Registry<GCS> GCRegistry;\n}\n\
    #define INSTREG(RC) \\\n  namespace legacy { \\\n\
    template<typename T> typename Registry<T>::node *Registry<T>::Head = nullptr; \\\n\
    template<typename T> void Registry<T>::add_node(typename Registry<T>::node *N) { Head = N; } \\\n\
    template RC::node *Registry<RC::type>::Head; \\\n\
    template void Registry<RC::type>::add_node(RC::node*); \\\n  }\n";

/// The user of [`WP378_REGISTRY`]'s macro.
const WP378_REGISTRY_USER: &str = "#include \"own.h\"\nusing namespace legacy;\n\
    INSTREG(GCRegistry)\nint user() { return Registry<GCS>::Head ? 1 : 0; }\n";

/// The stopping round's single refused site, a `crossing` at the invocation
/// with no pin, named `units_stay` in the round record and in the pins
/// explanation (never `no_unit_holder`, never a bare `pin none`).
fn wp378_registry_stop_is_units_stay(summary: &Value, pins: &[String]) {
    assert_eq!(get_str(summary, "stop_reason"), Some("pin_none"), "{summary:?}");
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!() };
    let last = rounds.len();
    let r = &rounds[last - 1];
    assert_eq!(get_str(r, "stop_reason"), Some("pin_none"), "{summary:?}");
    let by_reason = get_field(r, "pin_none_by_reason").unwrap();
    assert_eq!(get_u64(by_reason, "crossing"), Some(1), "{summary:?}");
    assert_eq!(wp378_none_causes(summary, last), (None, Some(1)), "{summary:?}");
    let text = &pins[last - 1];
    let site: Vec<&str> = text.lines().filter(|l| l.starts_with("site\t")).collect();
    assert_eq!(site.len(), 1, "{text}");
    assert!(site[0].starts_with("site\tsite_refused\tcrossing\t"), "{text}");
    assert!(site[0].ends_with("\tpins=0\tobs=1\tmacro=true\tnone=units_stay"), "{text}");
}

/// KNOWN LIMIT (Kiln WP-5011, explicit-instantiation holders). With the
/// typedef kept by policy (lib/IR's `llvm::GCRegistry`, pinned in round 1
/// there), the instantiation of `add_node` writes `RC::node` in a parameter
/// Kiln holds by its class's specialization (`Registry<GCS>`), so §11.9 (1)
/// names `legacy::Registry` and `legacy::GCRegistry`, both staying, while the
/// text moves with the namespace the macro opens. No pin cures it: the site is
/// refused `crossing` with no pin and its cause named `units_stay`. When Kiln
/// records the directive's declaration as the holder of these names and a pin
/// package keys it, this site pins and this test flips.
#[test]
fn known_limit_wp378_registry_instantiation_parameter_is_pin_none_units_stay() {
    let (summary, pins) = wp378_run(
        "wp378-registry-stay",
        WP378_REGISTRY,
        WP378_REGISTRY_USER,
        "stay legacy::GCRegistry\n",
    );
    wp378_registry_stop_is_units_stay(&summary, &pins);
}

/// The registry shape with nothing kept by policy: round 1 pins
/// `legacy::GCRegistry` and `legacy::Registry` (the namespace holder of the
/// other names set aside), and the next round stops on the same site,
/// `units_stay`. No round counts
/// `no_unit_holder`: that cause is a moving namespace or translation unit left
/// out, and no `pin none` here has one.
#[test]
fn wp378_registry_pin_none_is_units_stay_never_no_unit_holder() {
    let (summary, pins) = wp378_run("wp378-registry", WP378_REGISTRY, WP378_REGISTRY_USER, "");
    wp378_registry_stop_is_units_stay(&summary, &pins);
    assert!(
        pins[0].contains("\tlegacy::GCRegistry\tpins=2\tobs=1\tmacro=true\tnone=\n"),
        "{}",
        pins[0]
    );
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!() };
    for n in 1..=rounds.len() {
        assert_eq!(wp378_none_causes(&summary, n).0, None, "round {n}: {summary:?}");
    }
}

/// §11.9 order (RQ-11): when the holder, a moving nested namespace, is set
/// aside and the unit the name finds stays, step (3) still runs: a moving
/// `legacy::GR` declaring the written name is pinned, and the site is no
/// `pin none`. `GRT` is read-only, as in
/// [`wp378_namespace_holder_alone_is_counted_pin_none`].
#[test]
fn wp378_by_name_pins_after_the_namespace_holder_is_set_aside() {
    let own = "#pragma once\nnamespace legacy { using GR = long; namespace in {\n\
        template<class T> struct R { static int h; };\n\
        template<class T> int R<T>::h = 0;\nstruct G {};\nusing GR = G;\n} }\n";
    let a = "#include \"own.h\"\n#include \"../dep/grt.h\"\n\
        namespace legacy { namespace in { template int R<GRT>::h; } }\n\
        int user() { return legacy::in::R<legacy::in::G>::h + legacy::GR(0); }\n";
    let (summary, pins) =
        wp378_run_dep("wp378-byname", own, a, Some(WP378_GRT), "stay legacy::in::GR\n");
    assert_eq!(wp378_none_causes(&summary, 1), (None, None), "{summary:?}");
    assert!(pins[0].contains("\tlegacy::GR\tpins=1\t"), "{}", pins[0]);
}
