//! Review probes, round 3: which namespace witnesses still allow the
//! new-only trial end to end.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::{report, rows};
use super::*;

const LATER: &str = "#include \"dep/old.h\"\nnamespace { using namespace legacy; }\n";

fn probe(label: &str, bits: &str, body: &str, old: &str) -> (Option<String>, String, String) {
    let root = test_root(label);
    let header =
        format!("#include \"bits.h\"\nnamespace {{\nusing namespace legacy;\n{body}\n}}\n{LATER}");
    let files = vec![("bits.h", bits), ("shared.h", header.as_str()), ("dep/old.h", old)];
    let source = "#include \"shared.h\"\n";
    let summary = run_with_options(&root, "20", source, "", &files, &["--judged-control"]);
    let control = report(&summary).get("judged_control").unwrap();
    let reasons: Vec<_> = control
        .get("directive_skips")
        .map(|_| {
            rows(control, "directive_skips")
                .iter()
                .map(|s| get_str(s, "reason").unwrap().to_owned())
                .collect()
        })
        .unwrap_or_default();
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let stop = get_str(&summary, "stop_reason").unwrap().to_owned();
    println!(
        "PROBE {label}: stop={stop} skips={reasons:?} judgments={:?}",
        get_u64(control, "judgments")
    );
    for l in patch.lines().filter(|l| l.starts_with('+') || l.starts_with('-')) {
        println!("    {l}");
    }
    (reasons.first().cloned(), stop, patch)
}

fn allowed(label: &str, bits: &str, body: &str, old: &str) {
    let (reason, stop, patch) = probe(label, bits, body, old);
    assert_eq!(reason, None, "{label}");
    assert_eq!(stop, "refusal_free", "{label}");
    assert_eq!(
        patch.lines().filter(|l| l.starts_with("+using namespace")).collect::<Vec<_>>(),
        ["+using namespace ::acme;"],
        "{label}"
    );
}

fn held(label: &str, bits: &str, body: &str, old: &str) {
    let (reason, stop, patch) = probe(label, bits, body, old);
    assert_eq!(reason.as_deref(), Some("old_directive_view_in_use"), "{label}");
    assert_eq!(stop, "base_verified", "{label}");
    assert!(patch.is_empty(), "{label}: {patch}");
}

const OLD: &str = "namespace legacy { int spare(); }\n";
const DEEP: &str = "namespace legacy { struct Bits { unsigned width; };\nnamespace detail { struct Deep { int d; }; } }\n";
const USE_DEEP: &str =
    "template<class F> void each(unsigned n, F f) { detail::Deep d{1}; f(Bits{n + d.d}); }";

#[test]
fn zz_wp558_r3_moving_namespace_witness_still_allows() {
    allowed("zz-r3-ns", DEEP, USE_DEEP, OLD);
}

#[test]
fn zz_wp558_r3_prefix_named_staying_sibling_still_allows() {
    allowed(
        "zz-r3-sib",
        DEEP,
        USE_DEEP,
        "namespace legacy { namespace detail2 { int spare(); } }\n",
    );
}

#[test]
fn zz_wp558_r3_descendant_only_namespace_still_allows() {
    allowed(
        "zz-r3-desc",
        "namespace legacy { struct Bits { unsigned width; };\nnamespace detail { namespace sub { struct Deep { int d; }; } } }\n",
        "template<class F> void each(unsigned n, F f) { detail::sub::Deep d{1}; f(Bits{n + d.d}); }",
        OLD,
    );
}

#[test]
fn zz_wp558_r3_inline_namespace_still_allows() {
    allowed(
        "zz-r3-inline",
        "namespace legacy { struct Bits { unsigned width; };\ninline namespace v1 { struct Deep { int d; }; } }\n",
        "template<class F> void each(unsigned n, F f) { v1::Deep d{1}; f(Bits{n + d.d}); }",
        OLD,
    );
}

#[test]
fn zz_wp558_r3_rich_moving_namespace_still_allows() {
    allowed(
        "zz-r3-rich",
        "namespace legacy { struct Bits { unsigned width; };\nnamespace detail {\n\
         enum Kind { kA, kB };\nenum class Mode { On };\ntypedef int Old;\nusing New = int;\n\
         template<class T> struct Box { T v; T get() const { return v; } };\n\
         template<> struct Box<char> { char v; char get() const { return v; } };\n\
         template<class T> struct Box<T*> { T* v; };\n\
         struct Deep { int d; struct In { int i; }; enum { kIn }; friend bool operator==(Deep, Deep) { return true; } int m() const; };\n\
         inline int Deep::m() const { return d; }\n\
         template<class T> T id(T t) { return t; }\n\
         inline int var = 1;\nstatic int loc() { return 2; }\n} }\n",
        "template<class F> void each(unsigned n, F f) { detail::Deep d{1}; f(Bits{n + d.m() + detail::kA}); }",
        OLD,
    );
}

#[test]
fn zz_wp558_r3_measured_body_still_allows() {
    allowed(
        "zz-r3-measured",
        "namespace legacy {\nstruct APInt { unsigned w; unsigned long v; APInt(unsigned a, unsigned long b) : w(a), v(b) {}\n\
         APInt &operator++() { ++v; return *this; } bool operator!=(unsigned long o) const { return v != o; } };\n\
         inline APInt operator&(APInt a, const APInt &b) { a.v &= b.v; return a; }\n\
         struct KnownBits { APInt Zero; APInt One; KnownBits(unsigned b) : Zero(b, 0), One(b, 0) {}\n\
         unsigned getBitWidth() const { return Zero.w; } };\n}\n",
        "template <typename FnTy> void ForeachKnownBits(unsigned Bits, FnTy Fn) {\n\
         unsigned Max = 1u << Bits;\nKnownBits Known(Bits);\n\
         for (unsigned Zero = 0; Zero < Max; ++Zero) { Known.Zero.v = Zero; Fn(Known); }\n}\n\
         template <typename FnTy> void ForeachNum(const KnownBits &Known, FnTy Fn) {\n\
         unsigned Bits = Known.getBitWidth();\nfor (unsigned long i = 0; i < 4; ++i) { APInt N(Bits, i);\n\
         if ((N & Known.Zero) != 0) continue; Fn(N); }\n}",
        OLD,
    );
}

#[test]
fn zz_wp558_r3_staying_descendant_holds() {
    held("zz-r3-stay", DEEP, USE_DEEP, "namespace legacy { namespace detail { int spare(); } }\n");
    held(
        "zz-r3-stay2",
        DEEP,
        USE_DEEP,
        "namespace legacy { namespace detail { namespace sub { int spare(); } } }\n",
    );
}

#[test]
fn zz_wp558_r3_unkeyed_dependency_contents_of_the_namespace() {
    // The read-only file keeps the namespace open with nothing keyed in it.
    for (label, old) in [
        ("zz-r3-empty", "namespace legacy { namespace detail { } }\n"),
        (
            "zz-r3-alias",
            "namespace other { }\nnamespace legacy { namespace detail { namespace O = other; } }\n",
        ),
        (
            "zz-r3-usingd",
            "namespace other { int q(); }\nnamespace legacy { namespace detail { using other::q; } }\n",
        ),
        ("zz-r3-assert", "namespace legacy { namespace detail { static_assert(true, \"\"); } }\n"),
    ] {
        probe(label, DEEP, USE_DEEP, old);
    }
}

#[test]
fn zz_wp558_r3_moving_enumerator_and_member_keys_still_allow() {
    allowed(
        "zz-r3-enum",
        "namespace legacy { struct Bits { unsigned width; };\nenum Kind { kA = 1 };\ninline int fn() { return 1; } }\n",
        "template<class F> void each(unsigned n, F f) { f(Bits{n + kA + fn()}); }",
        OLD,
    );
}

fn between(
    label: &str,
    bits: &str,
    old: &str,
    lookup: &str,
    prefix: &str,
) -> (Option<String>, String) {
    let root = test_root(label);
    let header = format!(
        "#include \"bits.h\"\n{prefix}namespace {{\nusing namespace legacy;\n{USE_DEEP}\n}}\n#include \"dep/old.h\"\n{lookup}\nnamespace {{ using namespace legacy; }}\n"
    );
    let files = vec![("bits.h", bits), ("shared.h", header.as_str()), ("dep/old.h", old)];
    let summary =
        run_with_options(&root, "20", "#include \"shared.h\"\n", "", &files, &["--judged-control"]);
    let control = report(&summary).get("judged_control").unwrap();
    let reason = control
        .get("directive_skips")
        .map(|_| get_str(&rows(control, "directive_skips")[0], "reason").unwrap().to_owned());
    let stop = get_str(&summary, "stop_reason").unwrap().to_owned();
    println!(
        "PROBE {label}: stop={stop} skip={reason:?} judgments={:?}",
        get_u64(control, "judgments")
    );
    if std::env::var_os("ZZ_DUMP").is_some() {
        println!("UNITS {}", json::write_compact(control.get("units").unwrap()).unwrap());
        for (i, b) in rows(report(&summary), "blame").iter().enumerate() {
            println!(
                "BLAME {i} {}",
                b.get("refutations").map(|r| json::write_compact(r).unwrap()).unwrap_or_default()
            );
        }
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    for l in patch.lines().filter(|l| l.starts_with('+') || l.starts_with('-')) {
        println!("    {l}");
    }
    (reason, stop)
}

// A name needed from the dependency's reopening of a witnessed namespace
// that also has a mover: the old view must be kept, never replaced.
#[test]
fn zz_wp558_r3_names_the_dependency_keeps_in_a_moving_namespace() {
    let g = "namespace other { int q(int); }\nnamespace alt { struct W {}; }\n";
    for (label, old, lookup) in [
        (
            "zz-r3-b-using",
            "namespace legacy { namespace detail { using other::q; } }\n",
            "inline int use() { return detail::q(1); }",
        ),
        (
            "zz-r3-b-alias",
            "namespace legacy { namespace detail { namespace O = other; } }\n",
            "inline int use() { return detail::O::q(1); }",
        ),
        (
            "zz-r3-b-usingns",
            "namespace legacy { namespace detail { using namespace other; } }\n",
            "inline int use() { return detail::q(1); }",
        ),
        (
            "zz-r3-b-typedef",
            "namespace legacy { namespace detail { typedef alt::W W; } }\n",
            "inline int use() { detail::W w; (void)w; return 0; }",
        ),
        (
            "zz-r3-b-tmpl",
            "namespace legacy { namespace detail { using other::q; } }\n",
            "template<class T> int use(T t) { return detail::q(t); }",
        ),
    ] {
        let (reason, stop) = between(label, DEEP, old, lookup, g);
        assert_eq!(stop, "base_verified", "{label} {reason:?}");
    }
}

// The dependency keeps a nested namespace open through a using-directive
// or an alias found at the root; the global candidate would win silently.
#[test]
fn zz_wp558_r3_root_level_unkeyed_views() {
    let g = "namespace other { int q(int); }\nlong q(long);\n";
    for (label, old, lookup) in [
        (
            "zz-r3-r-using",
            "namespace legacy { using other::q; }\n",
            "inline long use() { return q(1); }",
        ),
        (
            "zz-r3-r-usingns",
            "namespace legacy { using namespace other; }\n",
            "inline long use() { return q(1); }",
        ),
        (
            "zz-r3-r-inline",
            "namespace legacy { inline namespace v2 { int q(int); } }\n",
            "inline long use() { return q(1); }",
        ),
        (
            "zz-r3-r-tmpl",
            "namespace legacy { using namespace other; }\n",
            "template<class T> long use(T t) { return q(t); }",
        ),
    ] {
        let (reason, stop) = between(label, DEEP, old, lookup, g);
        assert_eq!(stop, "base_verified", "{label} {reason:?}");
        if label == "zz-r3-r-tmpl" {
            // The first image already holds the single target here, so
            // the pair and its retry never arise. The judge refuses it.
            continue;
        }
        assert_eq!(reason.as_deref(), Some("old_directive_view_in_use"), "{label}");
    }
}

// The dependency nominates another namespace from inside the old root.
// A dependent call finds other::q only through the first directive.
#[test]
fn zz_wp558_r3_transitive_view_in_a_template() {
    let g = "namespace other { int q(int); struct S {}; int q(S); }\nlong q(long);\nlong q(...);\n";
    let old = "namespace legacy { using namespace other; }\n";
    for (label, lookup) in [
        ("zz-r3-t-def", "template<class T> long use(T t) { return q(t); }"),
        (
            "zz-r3-t-inst",
            "template<class T> long use(T t) { return q(t); }\ninline long go() { return use(1); }",
        ),
        (
            "zz-r3-t-sizeof",
            "template<class T> long use(T t) { return sizeof(q(t)); }\ninline long go() { return use(1); }",
        ),
        (
            "zz-r3-t-member",
            "template<class T> struct U { long get(T t) { return q(t); } };\ninline long go() { return U<int>().get(1); }",
        ),
        ("zz-r3-t-nondep", "template<class T> long use(T t) { return q(1) + t; }"),
    ] {
        let (_, stop) = between(label, DEEP, old, lookup, g);
        println!("RESULT {label} {stop}");
    }
}

// Two namespaces are found through the directive: one moves, the
// other lives only in the read-only dependency.
#[test]
fn zz_wp558_r3_a_staying_namespace_beside_a_moving_one_holds() {
    let (reason, stop) = between(
        "zz-r3-two-ns",
        DEEP,
        "namespace legacy { namespace io { int spare(); } }\n",
        "inline int use() { return io::spare(); }",
        "",
    );
    assert_eq!(stop, "base_verified");
    assert_eq!(reason.as_deref(), Some("old_directive_view_in_use"));
}

// The dependency keeps the witnessed namespace open with nothing keyed in
// it. No lookup needs those contents. Prints what the run decides.
#[test]
fn zz_wp558_r3_a_reopening_without_keyed_contents() {
    for (label, inner) in [
        ("zz-r3-u-empty", ""),
        ("zz-r3-u-using", "using other::q;"),
        ("zz-r3-u-alias", "namespace O = other;"),
    ] {
        let old = format!("namespace legacy {{ int spare(); namespace detail {{ {inner} }} }}\n");
        between(label, DEEP, &old, "", "namespace other { int q(int); }\n");
    }
}
