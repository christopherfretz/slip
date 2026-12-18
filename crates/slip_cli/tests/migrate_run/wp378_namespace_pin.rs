//! Pins never name a namespace, end to end (WP-378,
//! `spec/landed/migrate/WP-378.md`). A macro that opens the namespace itself and
//! explicitly instantiates a static data member (LLVM's
//! `LLVM_INSTANTIATE_REGISTRY` shape) writes names Kiln records as held by the
//! namespace: an explicit instantiation of a variable declares nothing
//! (`spec/ast.md` §18.3). Round 1 pinned that namespace beside the found units,
//! and round 2's fold stopped the run (`unit_unknown`: no members fact records a
//! namespace as a unit). Since Kiln WP-5011 (WP-383) the directive's written
//! declaration holds those names, so its unit is pinned instead.
use super::*;

/// Runs `slip migrate run` (`legacy` to `acme`) over `own.h` and `a.cpp`, with
/// `dep`, when given, written to `dep/grt.h` beside the owned tree (read-only:
/// `a.cpp` includes it as `../dep/grt.h`). Returns the test root (removed when
/// dropped), the summary and the store's pins explanation of each round, in
/// order. The run writes its patch
/// (`final.patch`), its image overlay (`vfs.json`), its declared container
/// (`declared.decl`) and its store (`store`) there, for [`wp389_judge`].
fn wp378_run_in(
    tag: &str,
    own: &str,
    a: &str,
    dep: Option<&str>,
    policy: &str,
) -> (case_scratch::Scratch, Value, Vec<String>) {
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
        ("--patch", &root.join("final.patch")),
        ("--relative-to", &src),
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
    (root, summary, pins)
}

/// Judges the image a [`wp378_run_in`] run at `root` wrote: Clang accepts
/// `a.cpp` on it, and `slip verify` verifies the observer (`spec/verify.md`).
/// Returns the patch, for messages.
fn wp389_judge(tag: &str, root: &Path) -> String {
    let src = root.join("src");
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    assert!(!patch.is_empty(), "{tag}: no edit at {}", root.display());
    let vfs = root.join("vfs.json");
    let output = oracle::oracle()
        .compile()
        .args(["-std=c++20", "-fsyntax-only"])
        .arg(format!("-I{}", src.display()))
        .arg("-ivfsoverlay")
        .arg(&vfs)
        .arg(src.join("a.cpp"))
        .output()
        .unwrap();
    assert!(
        output.status.success(),
        "{tag}: a.cpp post-image: {}\n{patch}",
        String::from_utf8_lossy(&output.stderr)
    );
    let verify_store = root.join("verify-store");
    let mut args = os(&["parse", "-j", "1"]);
    for (flag, path) in [
        ("--db", src.join("compile_commands.json")),
        ("--store", verify_store.clone()),
        ("--owned", src.clone()),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, None);
    assert_eq!(code, 0, "{tag}: parse: {out}\n{err}");
    let plan = out.lines().find_map(|l| l.strip_prefix("plan ")).unwrap().trim().to_owned();
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    let ov_id = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    wp343_publish_overlay(&root.join("store"), &verify_store, &ov_id);
    let Some(Value::Array(units)) = get_field(&summary, "units") else { panic!("{tag}: units") };
    let ids: Vec<_> = units.iter().map(|unit| get_str(unit, "observer").unwrap()).collect();
    let selection = root.join("verify-observers");
    fs::write(&selection, ids.join("\n")).unwrap();
    let report = root.join("verify-report.json");
    let mut args = os(&["verify", "--round", "1", "--findings", "1000", "-j", "1"]);
    args.extend(["--plan".into(), plan.into(), "--overlay".into(), ov_id.to_string().into()]);
    for (flag, path) in [
        ("--store", verify_store),
        ("--declared", root.join("declared.decl")),
        ("--harness-selection", selection),
        ("--report", report.clone()),
    ] {
        args.extend([OsString::from(flag), path.into()]);
    }
    let (code, out, err) = run_slip_env(&args, Some("1"));
    assert!(matches!(code, 0 | 1), "{tag}: verify: {out}\n{err}");
    let report = json::parse(&fs::read(&report).unwrap()).unwrap();
    wp343_verified(tag, &report, &patch);
    patch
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

/// WP-378's first macro shape: `INST(GR)` opens the namespace and explicitly
/// instantiates `R<GR>::h`. Its macro-body site pinned the moving unit its
/// names find (`legacy::R`), never their holder `legacy`. Since WP-258 every
/// observer's Kiln certifies renaming the `#define`'s `legacy`, so the
/// opening is renamed there in round 1: no site, no pin, and Clang and
/// `slip verify` accept the image.
/// (The name is the pre-WP-258 outcome, kept for the references to it.)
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
    let tag = "wp378-inst";
    let (root, summary, pins) = wp378_run_in(tag, own, a, None, "");
    wp378_renamed_at_definition(
        tag,
        &root,
        &summary,
        &pins,
        "+#define INST(C) namespace acme { \\\n",
    );
}

/// WP-378's coverage on the path WP-258 keeps refused: `INST` is also expanded
/// inside `other`, where its `legacy` opens `other::legacy`, so no observer's
/// rename of the `#define` is certified and the macro-written opening refuses
/// `macro_body`. As before WP-258, round 1 pins `legacy::R` (the unit the
/// explicit instantiation's names find), never the namespace `legacy`, with no
/// `pin none`; the run completes refusal-free, the `#define` unedited, and
/// Clang and `slip verify` accept the image.
#[test]
fn wp378_instantiation_in_a_refused_macro_opening_pins_units() {
    let own = "#pragma once\nnamespace legacy {\n\
        template<class T> struct R { static T* h; typedef T type; typedef T node; };\n\
        struct G {};\nusing GR = R<G>;\n}\n\
        namespace other { namespace legacy {\n\
        template<class T> struct R { static T* h; typedef T type; typedef T node; }; } }\n\
        #define INST(C) namespace legacy { \\\n\
        template<class T> T* R<T>::h = nullptr; \\\n\
        template C::node* R<C::type>::h; }\n";
    let a = "#include \"own.h\"\nusing namespace legacy;\nINST(GR)\n\
        namespace other { INST(::legacy::GR) }\n\
        int user() { return R<G>::h ? 1 : 0; }\n";
    let tag = "wp378-inst-refused";
    let (root, summary, pins) = wp378_run_in(tag, own, a, None, "");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(wp378_none_causes(&summary, 1), (None, None), "{summary:?}");
    assert_eq!(pins[0].lines().filter(|l| l.starts_with("pin\t")).count(), 1, "{}", pins[0]);
    let sites: Vec<&str> = pins[0].lines().filter(|l| l.starts_with("site\t")).collect();
    assert!(sites.iter().any(|l| l.starts_with("site\tsite_refused\tmacro_body\t")), "{}", pins[0]);
    assert!(sites.iter().all(|l| l.contains("\tlegacy::R\tpins=1\t")), "{}", pins[0]);
    let patch = wp389_judge(tag, &root);
    assert!(!patch.contains("+#define INST(C) namespace acme"), "{patch}");
}

/// The `site` lines of round `n`'s pin explanation that name `unit`, in `file`
/// (`a.cpp` or `own.h`).
fn wp378_sites_in<'a>(pins: &'a [String], n: usize, unit: &str, file: &str) -> Vec<&'a str> {
    pins[n - 1]
        .lines()
        .filter(|l| {
            l.starts_with("site\t")
                && l.contains(&format!("/src/{file}\t"))
                && l.contains(&format!("\t{unit}\t"))
        })
        .collect()
}

/// The `site` line of round `n`'s pin explanation in `a.cpp` (the invocation)
/// that names `unit`.
fn wp378_site<'a>(pins: &'a [String], n: usize, unit: &str) -> &'a str {
    let site = wp378_sites_in(pins, n, unit, "a.cpp");
    assert_eq!(site.len(), 1, "{unit}: {}", pins[n - 1]);
    site[0]
}

/// The run completes in two rounds, refusal-free, with no observer frozen:
/// round 1 pins the directive's unit, round 2 maps (WP-389).
fn wp389_completes(summary: &Value) {
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(summary, "plan_state"), Some("complete"), "{summary:?}");
    let Some(Value::Array(frozen)) = get_field(summary, "frozen_observers") else { panic!() };
    assert!(frozen.is_empty(), "{summary:?}");
    let Some(Value::Array(rounds)) = get_field(summary, "rounds") else { panic!() };
    assert_eq!(rounds.len(), 2, "{summary:?}");
    for r in rounds {
        assert_eq!(get_u64(r, "h_violation"), Some(0), "{summary:?}");
    }
}

/// WP-378's holder shape, flipped by Kiln WP-5011 (WP-383): the directive's
/// written declaration, not the namespace, holds its names, so with
/// `legacy::GR` kept the site pins the directive's unit `legacy::R`: no
/// `pin none`, no cause counted.
///
/// WP-389 (was WP-383's known limit): with `legacy::R` kept, the next round's
/// placement world finds `R<G>::h`'s instantiated definition among the
/// members of `own.h`'s opening. It has no text of its own; Kiln records the
/// out-of-line definition it was instantiated from (`Ast::instantiated_from`),
/// in the stayer segment with `R`, so its π is `S` and the basis is honest
/// (it was `M`, the side of text in no segment: a broken basis, RQ-1, that
/// froze the observer). Round 2 maps, and Clang and `slip verify` accept the
/// image.
///
/// `GRT` is a read-only header's macro, so its body name is class X (an owned
/// macro's body is tier-2 text since WP-373, written rooted).
#[test]
fn wp389_directive_holder_pins_its_unit_then_round_2_maps() {
    let own = "#pragma once\nnamespace legacy {\ntemplate<class T> struct R { static int h; };\n\
        template<class T> int R<T>::h = 0;\nstruct G {};\nusing GR = G;\n}\n";
    let a = "#include \"own.h\"\n#include \"../dep/grt.h\"\n\
        namespace legacy { template int R<GRT>::h; }\n\
        int user() { return legacy::R<legacy::G>::h; }\n";
    let tag = "wp378-holder";
    let (root, summary, pins) = wp378_run_in(tag, own, a, Some(WP378_GRT), "stay legacy::GR\n");
    assert_eq!(wp378_none_causes(&summary, 1), (None, None), "{summary:?}");
    let site = wp378_site(&pins, 1, "legacy::R");
    assert!(site.starts_with("site\tsite_refused\tmacro_body\t"), "{site}");
    assert!(site.ends_with("\tpins=1\tobs=1\tmacro=true\tnone=\tspell="), "{site}");
    wp389_completes(&summary);
    // `R` and its definition stay in `legacy`, `G` moves; the directive's
    // opening is not edited.
    let patch = wp389_judge(tag, &root);
    for line in [
        " namespace legacy { template int R<GRT>::h; }\n",
        "+int user() { return legacy::R<acme::G>::h; }\n",
        "+template<class T> int R<T>::h = 0; } namespace acme {\n struct G {};\n",
    ] {
        assert!(patch.contains(line), "{line}\n{patch}");
    }
}

/// LLVM's `LLVM_INSTANTIATE_REGISTRY`: a macro opens the namespace and
/// explicitly instantiates a class template's static members, one of them a
/// member function whose parameter type is written `RC::node` (`RC` the macro's
/// argument).
pub(super) const WP378_REGISTRY: &str = "#pragma once\nnamespace legacy {\n\
    template<class T> class Registry { public: typedef T type; class node { public: node* Next; };\n\
    static node* Head; static void add_node(node* N); };\n\
    struct GCS {};\ntypedef Registry<GCS> GCRegistry;\n}\n\
    #define INSTREG(RC) \\\n  namespace legacy { \\\n\
    template<typename T> typename Registry<T>::node *Registry<T>::Head = nullptr; \\\n\
    template<typename T> void Registry<T>::add_node(typename Registry<T>::node *N) { Head = N; } \\\n\
    template RC::node *Registry<RC::type>::Head; \\\n\
    template void Registry<RC::type>::add_node(RC::node*); \\\n  }\n";

/// The user of [`WP378_REGISTRY`]'s macro.
pub(super) const WP378_REGISTRY_USER: &str = "#include \"own.h\"\nusing namespace legacy;\n\
    INSTREG(GCRegistry)\nint user() { return Registry<GCS>::Head ? 1 : 0; }\n";

/// The run completes refusal-free in one round with no pin: the macro's root
/// opening is renamed at its `#define` (`define`, a line of the patch) at
/// tier 2 (WP-258), and Clang and `slip verify` accept the image.
fn wp378_renamed_at_definition(
    tag: &str,
    root: &Path,
    summary: &Value,
    pins: &[String],
    define: &str,
) {
    assert_eq!(get_str(summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(summary, "plan_state"), Some("complete"), "{summary:?}");
    assert_eq!(get_u64(summary, "rounds_run"), Some(1), "{summary:?}");
    assert_eq!(get_u64(summary, "pins_added"), Some(0), "{summary:?}");
    assert_eq!(get_u64(summary, "macro_edited_t2"), Some(1), "{summary:?}");
    assert!(!pins[0].lines().any(|l| l.starts_with("pin\t")), "{}", pins[0]);
    let patch = wp389_judge(tag, root);
    assert!(patch.contains(define), "{define}\n{patch}");
}

/// Was WP-378's known limit (`units_stay`), cured by Kiln WP-5011 (WP-383):
/// with the typedef kept by policy (lib/IR's `llvm::GCRegistry`), the
/// instantiation of `add_node` writes `RC::node` in a parameter Kiln adopts
/// onto the directive's written declaration, whose unit is
/// `legacy::Registry`, and the macro-body site pinned it. Since WP-258 the
/// macro's root opening is renamed at its `#define` instead; the kept
/// typedef is still found through the invocation's `using namespace legacy`.
/// (The name is the pre-WP-258 outcome, kept for the references to it.)
#[test]
fn wp378_registry_instantiation_parameter_pins_the_directive_unit() {
    let tag = "wp378-registry-stay";
    let (root, summary, pins) =
        wp378_run_in(tag, WP378_REGISTRY, WP378_REGISTRY_USER, None, "stay legacy::GCRegistry\n");
    wp378_renamed_at_definition(tag, &root, &summary, &pins, "+  namespace acme { \\\n");
}

/// The registry shape with nothing kept by policy. Before WP-5011 (WP-378)
/// it stopped `pin none` (`units_stay`) in round 2; until WP-258 round 1
/// pinned `legacy::Registry` (the directive's unit) and the next round
/// completed. Now the macro's root opening is renamed at its `#define` in
/// round 1 (`wp387_h1a_registry_lands_verified` checks the head obligations).
/// (The name is the pre-WP-258 outcome, kept for the references to it.)
#[test]
fn wp378_registry_pins_both_units_and_completes() {
    let tag = "wp378-registry";
    let (root, summary, pins) = wp378_run_in(tag, WP378_REGISTRY, WP378_REGISTRY_USER, None, "");
    wp378_renamed_at_definition(tag, &root, &summary, &pins, "+  namespace acme { \\\n");
}

/// WP-378's §11.9 order shape (RQ-11), flipped by Kiln WP-5011 (WP-383): the
/// holder of the directive's names is its written declaration, no longer the
/// moving nested namespace, so nothing is set aside and the site pins the
/// directive's unit `legacy::in::R`, not by name (`legacy::GR`, step (3)).
/// With `legacy::in::R` kept, the next round maps as
/// [`wp389_directive_holder_pins_its_unit_then_round_2_maps`] does (WP-389).
///
/// `GRT` is a read-only header's macro, so its body name is class X (an owned
/// macro's body is tier-2 text since WP-373, written rooted).
#[test]
fn wp389_nested_directive_holder_pins_its_unit_not_by_name() {
    let own = "#pragma once\nnamespace legacy { using GR = long; namespace in {\n\
        template<class T> struct R { static int h; };\n\
        template<class T> int R<T>::h = 0;\nstruct G {};\nusing GR = G;\n} }\n";
    let a = "#include \"own.h\"\n#include \"../dep/grt.h\"\n\
        namespace legacy { namespace in { template int R<GRT>::h; } }\n\
        int user() { return legacy::in::R<legacy::in::G>::h + legacy::GR(0); }\n";
    let tag = "wp378-byname";
    let (root, summary, pins) = wp378_run_in(tag, own, a, Some(WP378_GRT), "stay legacy::in::GR\n");
    assert_eq!(wp378_none_causes(&summary, 1), (None, None), "{summary:?}");
    let site = wp378_site(&pins, 1, "legacy::in::R");
    assert!(site.starts_with("site\tsite_refused\tmacro_body\t"), "{site}");
    assert!(site.ends_with("\tpins=1\tobs=1\tmacro=true\tnone=\tspell="), "{site}");
    assert!(!pins[0].contains("\tlegacy::GR\t"), "{}", pins[0]);
    wp389_completes(&summary);
    // `legacy::in` stays whole (`R` and `G` pinned); the directive's opening is
    // not edited.
    let patch = wp389_judge(tag, &root);
    for line in [
        " namespace legacy { namespace in { template int R<GRT>::h; } }\n",
        "+}} namespace legacy { namespace in { template<class T> struct R { static int h; };\n",
    ] {
        assert!(patch.contains(line), "{line}\n{patch}");
    }
}

/// WP-389's rule reaches every instance with no text
/// (`spec/landed/migrate/WP-389.md`): the members of `R<int>`, its nested
/// class's static member and the hidden friend `g(R<int>)` take `R`'s stayer
/// side, so in the mover `m` the ADL call `g(r)` (class A) and the member call
/// `r.f()` (class L) propose `spell_s` (`relocate_requalify`'s
/// `wp389_every_textless_instance_takes_its_patterns_side`). Neither has a
/// site: the run completes in one round, the apply leaves both calls as
/// written, and Clang and `slip verify` accept the image.
#[test]
fn wp389_every_textless_instance_maps_and_verifies() {
    let a = "namespace legacy {\n\
        template<class T> struct R { static int h; int f(); struct I { static int k; }; \
        enum E { e0 }; friend int g(R) { return 2; } };\n\
        template<class T> int R<T>::h = 0;\n\
        template<class T> int R<T>::f() { return h; }\n\
        template<class T> int R<T>::I::k = 0;\n\
        int m() { R<int> r; return g(r) + R<int>::h + r.f() + R<int>::I::k + R<int>::e0; }\n\
        }\n\
        template struct legacy::R<char>;\n\
        int u() { return legacy::R<long>::h + legacy::m(); }\n";
    let tag = "wp389-reach";
    let (root, summary, _) = wp378_run_in(tag, "#pragma once\n", a, None, "stay legacy::R\n");
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{summary:?}");
    assert_eq!(get_str(&summary, "plan_state"), Some("complete"), "{summary:?}");
    let Some(Value::Array(rounds)) = get_field(&summary, "rounds") else { panic!() };
    assert_eq!(rounds.len(), 1, "{summary:?}");
    assert_eq!(get_u64(&rounds[0], "h_violation"), Some(0), "{summary:?}");
    let patch = wp389_judge(tag, &root);
    for line in [
        "+int m() { ::legacy::R<int> r; return g(r) + ::legacy::R<int>::h + r.f() + \
         ::legacy::R<int>::I::k + ::legacy::R<int>::e0; }\n",
        "+int u() { return legacy::R<long>::h + acme::m(); }\n",
        " template struct legacy::R<char>;\n",
    ] {
        assert!(patch.contains(line), "{line}\n{patch}");
    }
}
