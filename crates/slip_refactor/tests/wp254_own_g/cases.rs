//! WP-254 fix round 2 (design 254r, `docs/design/notes/254r-own-g-spelling-and-kept.md`):
//! permanent render tests of the binding rule (§1, classes A and E) and of the one
//! derivation of `kept` (§3, classes B and C). Each case converges under `Unwired`,
//! renders, and has clang accept the pre and post images; under `slip_cli`'s
//! `relocate_render_verify` the post is `verified` too. Where a case holds a unit by
//! `S1g`, the same facts folded under `Derived::Wired` release it.
//!
//! The C++ of every shape is design 254r's `254r-cxx/` (`gen_cases.py`, clang-19).

use super::*;

/// The fold of `r`'s facts under `Derived::Wired` (no `S1g`).
fn wired(r: &Done) -> FoldOutput {
    let mut opts = FoldOptions::new(
        r.fx.rule.clone(),
        r.fx.ownership.clone(),
        Wraps::Wired,
        Derived::Wired,
    );
    fold(&r.fx.shards, &r.fx.store.blobs, &r.fx.files_map, &mut opts)
        .unwrap_or_else(|e| panic!("fold under Derived::Wired: {e}"))
}

/// `name` is held by `S1g` alone under `Unwired`, is in `kept`, and is released under
/// `Wired`.
fn assert_s1g(r: &Done, name: &str) {
    assert_eq!(r.reasons(name), vec![StayReason::S1gGenerated], "{name}:\n{}", r.summary());
    assert_s1g_released(r, name);
}

/// `name` is held by `S1g` (with any other reason but `S1`) under `Unwired`, is in
/// `kept`, and `Wired` releases the `S1g`.
fn assert_s1g_released(r: &Done, name: &str) {
    let reasons = r.reasons(name);
    assert!(
        reasons.contains(&StayReason::S1gGenerated)
            && !reasons.contains(&StayReason::S1Dependency),
        "{name}: {reasons:?}\n{}",
        r.summary()
    );
    let k = r.fx.key(name);
    assert!(r.out.stay_set.kept.contains(&k), "{name} must be in kept:\n{}", r.summary());
    let w = wired(r);
    assert!(
        !w.stay_set.get(&k).is_some_and(|rs| rs.contains(&StayReason::S1gGenerated)),
        "{name}: Wired must release S1g: {:?}",
        w.stay_set.get(&k)
    );
}

/// The case converged in one round: no refusal anywhere.
fn assert_no_refusal(r: &Done) {
    assert_eq!(r.rounds.len(), 1, "no refusal expected:\n{}", r.summary());
}

fn count(out: &FoldOutput, name: &str) -> u64 {
    out.counters.iter().find(|c| c.name == name).map_or(0, |c| c.value)
}

/// The post image of `rel` as the case rendered it.
fn post(r: &Done, rel: &str) -> String {
    std::fs::read_to_string(r.fx.tree.root().join("zz_post").join(rel)).unwrap()
}

/// Every ownership name of `r`'s facts by fold key: program-wide keys, and both the raw
/// key and the `local_unit_key` of a TU-local entry.
fn names_by_key(fx: &Fixture) -> BTreeMap<Digest, String> {
    let mut m = BTreeMap::new();
    for obs in &fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) {
                let fact = OwnershipFact::from_bytes(pl).unwrap();
                for ent in fact.entities {
                    m.insert(ent.key, ent.name);
                }
                for ent in fact.local {
                    m.insert(slip_model::migrate::local_unit_key(&ent.key, &blob.file), ent.name.clone());
                    m.insert(ent.key, ent.name);
                }
            }
        }
    }
    m
}

/// `kept` by name (a key with no ownership name is `?<hex prefix>`), sorted.
fn kept_names(r: &Done) -> Vec<String> {
    let by = names_by_key(&r.fx);
    let mut v: Vec<String> = r
        .out
        .stay_set
        .kept
        .iter()
        .map(|k| by.get(k).cloned().unwrap_or_else(|| format!("?{}", &k.to_string()[..8])))
        .collect();
    v.sort();
    v
}

/// `local_kept` by name and file name (relative), sorted.
fn local_kept_names(r: &Done) -> Vec<String> {
    let by = names_by_key(&r.fx);
    let root = format!("{}/", r.fx.tree.root().to_string_lossy());
    let mut v: Vec<String> = r
        .out
        .stay_set
        .local_kept
        .iter()
        .map(|l| {
            let file = String::from_utf8_lossy(&l.file);
            let rel = file.strip_prefix(&root).unwrap_or(&file).to_owned();
            let n = by.get(&l.key).cloned().unwrap_or_else(|| format!("?{}", &l.key.to_string()[..8]));
            format!("{n} @{rel}")
        })
        .collect();
    v.sort();
    v
}

// ===================================================================================
// §1 (class A, E): the binding tokens' spelling decides P2.

const API: &str = "#pragma once\nnamespace legacy { int q(); int mv(); }\n";
const USE: &str = "namespace legacy { int mv() { return 2; } }\n\
                   int main() { return $(legacy::q|legacy::q)() + $(legacy::mv|legacy::mv)(); }\n";

/// `a.cpp` of a §1.3 row: `api.h`, then the macro header (unless forced in), the row's
/// own text, then `mv`'s definition and the uses.
fn a_cpp(hdr: Option<&str>, extra: &str, text: &str) -> String {
    let inc = hdr.map(|h| format!("#include \"{h}\"\n")).unwrap_or_default();
    format!("#include \"api.h\"\n{inc}{extra}{text}\n{USE}")
}

/// c01 (round 2 WA-A, verbatim): the whole qualified definition in a rebuilt macro body,
/// expanded in owned code. `q` is `S1g`, `mv` moves; the rendered `api.h` splits into
/// `legacy { q }` and `acme { mv }`, and `gen/m.h` is byte-identical.
#[test]
fn own_g_rebuilt_macro_spelled_qualified_definition_stays_s1g_render() {
    let m = "#pragma once\n#define DEF_Q int legacy::q() { return 1; }\n";
    let a = a_cpp(Some("gen/m.h"), "", "DEF_Q");
    let files = [("api.h", API), ("gen/m.h", m), ("a.cpp", a.as_str())];
    let r = run("own_g_c01_render", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert_s1g(&r, "legacy::q()");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    assert_eq!(count(&r.out, "m4.fold.generated_held"), 1);
    assert_eq!(post(&r, "gen/m.h"), m, "the rebuilt file is never edited");
    let api = post(&r, "api.h");
    let flat: String = api.chars().filter(|c| !c.is_whitespace()).collect();
    assert!(
        flat.contains("namespacelegacy{intq();}") && flat.contains("namespaceacme{intmv();}"),
        "api.h must split into legacy {{ q }} and acme {{ mv }}:\n{api}"
    );
}

/// c02: a rebuilt macro supplies only the qualifier (`#define LNS legacy::`).
#[test]
fn own_g_rebuilt_macro_qualifier_only_stays_s1g() {
    let m = "#pragma once\n#define LNS legacy::\n";
    let a = a_cpp(Some("gen/m.h"), "", "int LNS q() { return 1; }");
    let files = [("api.h", API), ("gen/m.h", m), ("a.cpp", a.as_str())];
    let r = run("own_g_c02", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert_s1g(&r, "legacy::q()");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
}

/// c03: a rebuilt function-like macro, the qualifier in its body, the name an owned
/// argument.
#[test]
fn own_g_rebuilt_fnlike_qualifier_in_body_stays_s1g() {
    let m = "#pragma once\n#define DEFN(n) int legacy::n() { return 1; }\n";
    let a = a_cpp(Some("gen/m.h"), "", "DEFN(q)");
    let files = [("api.h", API), ("gen/m.h", m), ("a.cpp", a.as_str())];
    let r = run("own_g_c03", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert_s1g(&r, "legacy::q()");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
}

/// c05: c01's macro reached only through `-include gen/m.h` (a macro belongs to the file
/// its `#define` is spelled in, however that file was reached).
#[test]
fn own_g_rebuilt_macro_through_forced_include_stays_s1g() {
    let m = "#pragma once\n#define DEF_Q int legacy::q() { return 1; }\n";
    let a = a_cpp(None, "", "DEF_Q");
    let files = [("api.h", API), ("gen/m.h", m), ("a.cpp", a.as_str())];
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-include", "gen/m.h"])];
    let r = run("own_g_c05", &files, obs, "");
    assert_no_refusal(&r);
    assert_s1g(&r, "legacy::q()");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
}

/// c06a (a rebuilt macro whose qualifier is another rebuilt macro's body) and c06b (an
/// owned macro whose body names the rebuilt macro): the binding token is spelled in the
/// rebuilt file at any depth.
#[test]
fn own_g_rebuilt_macro_nested_stays_s1g() {
    let m = "#pragma once\n#define INNER legacy\n#define DEF_Q int INNER::q() { return 1; }\n";
    let a = a_cpp(Some("gen/m.h"), "", "DEF_Q");
    let files = [("api.h", API), ("gen/m.h", m), ("a.cpp", a.as_str())];
    let r = run("own_g_c06a", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert_s1g(&r, "legacy::q()");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());

    let m = "#pragma once\n#define DEF_Q int legacy::q() { return 1; }\n";
    let a = a_cpp(Some("gen/m.h"), "#define WRAP DEF_Q\n", "WRAP");
    let files = [("api.h", API), ("gen/m.h", m), ("a.cpp", a.as_str())];
    let r = run("own_g_c06b", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert_s1g(&r, "legacy::q()");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
}

/// c07a: the qualifier is a token pasted by a rebuilt macro (`a##cy`): made by a
/// definition spelled in the rebuilt file.
#[test]
fn own_g_rebuilt_paste_made_qualifier_stays_s1g() {
    let m = "#pragma once\n#define DEFP(a) int a##cy::q() { return 1; }\n";
    let a = a_cpp(Some("gen/m.h"), "", "DEFP(lega)");
    let files = [("api.h", API), ("gen/m.h", m), ("a.cpp", a.as_str())];
    let r = run("own_g_c07a", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert_s1g(&r, "legacy::q()");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
}

/// c07c: a name pasted by a rebuilt macro inside an owned opening: what binds it to
/// `legacy` is the owned opening's name, so it moves with the owned block (design 09 §10
/// row 1), and its qualified definition at file scope is rewritten.
#[test]
fn own_g_rebuilt_paste_made_name_in_owned_opening_moves() {
    let files = [
        ("gen/m.h", "#pragma once\n#define DECLP(n) int n##_x();\n"),
        (
            "a.cpp",
            "#include \"gen/m.h\"\n\
             namespace legacy { DECLP(q) int u() { return q_x(); } }\n\
             int $(legacy::q_x|legacy::q_x)() { return 1; }\n\
             int main() { return $(legacy::u|legacy::u)(); }\n",
        ),
    ];
    let r = run("own_g_c07c", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert!(!r.stays("legacy::q_x()"), "{}", r.summary());
    assert!(!r.stays("legacy::u()"), "{}", r.summary());
    assert_eq!(count(&r.out, "m4.fold.generated_held"), 0);
}

/// c08: a stringised name is no declaration and no reference: no reason, no refusal,
/// no edit of the string.
#[test]
fn own_g_stringised_name_is_no_declaration() {
    let m = "#pragma once\n#define STR(x) #x\n";
    let a = a_cpp(
        Some("gen/m.h"),
        "",
        "const char* s = STR(legacy::q);\nstatic_assert(sizeof(STR(legacy::q)) == 10);",
    );
    let files = [("api.h", API), ("gen/m.h", m), ("a.cpp", a.as_str())];
    let r = run("own_g_c08", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    // `q` is declared only (S2); nothing holds it as generated.
    assert_eq!(r.reasons("legacy::q()"), vec![StayReason::S2DeclaredOnly], "{}", r.summary());
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    assert_eq!(count(&r.out, "m4.fold.generated_held"), 0);
    let a_post = post(&r, "a.cpp");
    assert!(a_post.contains("STR(legacy::q);"), "the string keeps its bytes:\n{a_post}");
}

/// c09 (read-only twin of c01): the name `q` is spelled in the read-only body, so P1
/// decides first: `S1`.
#[test]
fn own_g_readonly_macro_spelled_qualified_definition_is_s1() {
    let m = "#pragma once\n#define DEF_Q int legacy::q() { return 1; }\n";
    let a = a_cpp(Some("dep/m.h"), "", "DEF_Q");
    let files = [("api.h", API), ("dep/m.h", m), ("a.cpp", a.as_str())];
    let r = run("own_g_c09", &files, &one("a.cpp"), "");
    assert_eq!(r.reasons("legacy::q()"), vec![StayReason::S1Dependency], "{}", r.summary());
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    assert_eq!(count(&r.out, "m4.fold.generated_held"), 0);
}

/// c10c (read-only twin of c07a): the name `q` is in the read-only body (P1 first): `S1`.
#[test]
fn own_g_readonly_paste_name_in_body_is_s1() {
    let m = "#pragma once\n#define DEFP(a) int a##cy::q() { return 1; }\n";
    let a = a_cpp(Some("dep/m.h"), "", "DEFP(lega)");
    let files = [("api.h", API), ("dep/m.h", m), ("a.cpp", a.as_str())];
    let r = run("own_g_c10c", &files, &one("a.cpp"), "");
    assert_eq!(r.reasons("legacy::q()"), vec![StayReason::S1Dependency], "{}", r.summary());
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    assert_eq!(count(&r.out, "m4.fold.generated_held"), 0);
}

const C11_GEN: &str = "#pragma once\n\
                       #define GEN_DECLS namespace legacy { int g(); }\n\
                       #define LEGACY_NAME legacy\n";
const C11_A_H: &str = "#pragma once\n#include \"gen/m.h\"\nGEN_DECLS\n\
                       namespace LEGACY_NAME { int h(); }\n\
                       namespace legacy { inline int mv() { return 2; } inline int use() { return $(g|legacy::g)() + $(h|legacy::h)(); } }\n";
const C11_A_CPP: &str = "#include \"a.h\"\nint main() { return $(legacy::use|legacy::use)(); }\n";

/// c11: an opening whose name token is spelled in a rebuilt macro body (`GEN_DECLS`, and
/// `namespace LEGACY_NAME {`) is a rebuilt root, wherever it is expanded: `g` and `h`
/// are `S1g` (no `macro_body` refusal), their uses are requalified, `mv` moves.
#[test]
fn own_g_rebuilt_macro_spelled_opening_is_rebuilt_root() {
    let files = [("gen/m.h", C11_GEN), ("a.h", C11_A_H), ("a.cpp", C11_A_CPP)];
    let r = run("own_g_c11", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    // Declared only, as in `254r-cxx/c11`: `S2` as well.
    assert_s1g_released(&r, "legacy::g()");
    assert_s1g_released(&r, "legacy::h()");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    assert!(!r.stays("legacy::use()"), "{}", r.summary());
}

/// A rebuilt macro that spells only the keyword (`#define NS namespace`) while the
/// opening's name is an owned file token: the binding token is owned and editable
/// (design 254r §1.2 row 4), so the opening is no rebuilt root and nothing is `S1g`. An
/// all-movers block moves (its owned name token rewritten); a block split by a pin keeps
/// the macro-spelled header on its stayer and wraps the mover; both verify. (Design
/// 254r §1.3 expected the `macro_body` refusal here and named this test
/// `…_refuses_macro_body`; no refusal is needed: the header is never rewritten
/// except its owned name token.)
#[test]
fn own_g_rebuilt_macro_keyword_only_opening_is_owned_binding() {
    let files = [
        ("gen/m.h", "#pragma once\n#define NS namespace\n"),
        (
            "a.h",
            "#pragma once\n#include \"gen/m.h\"\n\
             NS legacy { inline int k() { return 1; } inline int k2() { return 2; } }\n\
             namespace legacy { inline int use() { return $(k|legacy::k)() + $(k2|legacy::k2)(); } }\n",
        ),
        ("a.cpp", "#include \"a.h\"\nint main() { return $(legacy::use|legacy::use)(); }\n"),
    ];
    let r = run("own_g_kw_only_movers", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert!(!r.stays("legacy::k()") && !r.stays("legacy::k2()"), "{}", r.summary());
    assert_eq!(count(&r.out, "m4.fold.generated_held"), 0);

    let r = run("own_g_kw_only_split", &files, &one("a.cpp"), "stay legacy::k\n");
    assert_no_refusal(&r);
    assert_eq!(r.reasons("legacy::k()"), vec![StayReason::S3Policy], "{}", r.summary());
    assert!(!r.stays("legacy::k2()"), "{}", r.summary());
    assert_eq!(count(&r.out, "m4.fold.generated_held"), 0);
}

// ===================================================================================
// §3 (class B, C): one enumerator of an opening's units; the fold decides nothing.

const OTHER: &str = "#pragma once\nnamespace other { int o; inline int of() { return 0; } }\n";
const MV_USE: &str = "namespace legacy { int mv() { return 5; } }\n\
                      int main() { return $(legacy::mv|legacy::mv)(); }\n";

fn kept_case(tag: &str, k_h: &str) -> Done {
    let a = format!("#include \"gen/k.h\"\n{MV_USE}");
    let files = [("dep/other.h", OTHER), ("gen/k.h", k_h), ("a.cpp", a.as_str())];
    let r = run(tag, &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    r
}

/// SF-B (both gaps): an anonymous union at namespace scope in a rebuilt root. Its member
/// `legacy::kau` (keyed directly under the namespace; gap 1) and the unnamed object
/// variable (gap 2) are both in `kept`, and the post is `verified`. Variant: the same in
/// an unnamed namespace, both in `local_kept`.
#[test]
fn own_g_rebuilt_root_anonymous_union_verify() {
    let r = kept_case(
        "own_g_anon_union",
        "#pragma once\nnamespace legacy { static union { int kau; }; }\n",
    );
    assert_eq!(kept_names(&r), ["legacy::(anonymous union)", "legacy::kau"]);
    // `static`: the object is TU-local.
    assert_eq!(local_kept_names(&r), ["legacy::(unnamed) @gen/k.h"]);
    let r = kept_case(
        "own_g_anon_union_unnamed_ns",
        "#pragma once\nnamespace legacy { namespace { union { int kau2; }; } }\n",
    );
    assert_eq!(kept_names(&r), Vec::<String>::new());
    assert_eq!(
        local_kept_names(&r),
        [
            "legacy::(anonymous namespace)::(anonymous union) @gen/k.h",
            "legacy::(anonymous namespace)::(unnamed) @gen/k.h",
            "legacy::(anonymous namespace)::kau2 @gen/k.h",
        ]
    );
}

/// Unnamed-namespace content units in a rebuilt root (a using-directive, a
/// using-declaration and its shadow, a `static_assert`, a variable): exactly these in
/// `local_kept` (the implicit using-directive of the unnamed namespace is Kiln's
/// `UnitClass::OnDemand`, not a unit), and the post verifies (each `local_kept` line
/// binds its unit: M12).
#[test]
fn own_g_rebuilt_root_unnamed_ns_content_units_local_kept() {
    let r = kept_case(
        "own_g_unnamed_content",
        "#pragma once\n#include \"dep/other.h\"\nnamespace legacy {\n\
         namespace { using namespace ::other; static_assert(sizeof(int) > 0); int kl = 0; }\n\
         namespace { using ::other::of; }\n}\n",
    );
    assert_eq!(kept_names(&r), Vec::<String>::new());
    // The using-directive and the `static_assert` (content keys), `kl`, and the
    // using-declaration with its shadow; not the unnamed namespaces' implicit directives.
    assert_eq!(
        local_kept_names(&r),
        [
            "legacy::(anonymous namespace)::(unnamed) @gen/k.h",
            "legacy::(anonymous namespace)::(unnamed) @gen/k.h",
            "legacy::(anonymous namespace)::kl @gen/k.h",
            "legacy::(anonymous namespace)::of @gen/k.h",
            "legacy::(anonymous namespace)::of @gen/k.h",
        ]
    );
}

/// A class-scope using-declaration in a rebuilt root is no unit under the namespace and is
/// never enumerated: `kept` is exactly `{KB, KD}`.
#[test]
fn own_g_rebuilt_root_class_using_decl_not_kept() {
    let r = kept_case(
        "own_g_class_using",
        "#pragma once\nnamespace legacy { struct KB { int b; }; struct KD : KB { using KB::b; }; }\n",
    );
    assert_eq!(kept_names(&r), vec!["legacy::KB".to_owned(), "legacy::KD".to_owned()]);
    assert!(r.out.stay_set.local_kept.is_empty(), "{:?}", local_kept_names(&r));
}

/// A linkage specification in a rebuilt root, with a function and a content unit in it:
/// exactly the owned enumerator's keys in `kept`, and `verified` (the M13 tripwire of
/// design 254r §3.2).
#[test]
fn own_g_rebuilt_root_linkage_spec_content_exact_kept() {
    let r = kept_case(
        "own_g_linkage_spec",
        "#pragma once\nnamespace legacy { extern \"C\" { int kc(); static_assert(sizeof(int) > 0); } \
         extern \"C++\" { int kcpp(); static_assert(sizeof(char) == 1); } }\n",
    );
    // `kc` has C language linkage: no key under the namespace (verify's
    // `c_linkage_in_rebuilt`); the two `static_assert`s are content keys.
    assert_eq!(kept_names(&r), ["legacy::(unnamed)", "legacy::(unnamed)", "legacy::kcpp()"]);
    assert!(r.out.stay_set.local_kept.is_empty(), "{:?}", local_kept_names(&r));
}

/// `using enum` (its shadows are written for a rebuilt root, ledger row 73) and explicit
/// instantiations (a member instantiation is a non-unit `cover()` maps to its owner) in a
/// rebuilt root: exact `kept`, `verified`.
#[test]
fn own_g_rebuilt_root_using_enum_and_explicit_instantiation_exact_kept() {
    let r = kept_case(
        "own_g_using_enum_inst",
        "#pragma once\nnamespace legacy {\nenum class KE { ka, kb };\nusing enum KE;\n\
         template <class T> struct KS { template <class U> int mt() { return 0; } };\n\
         template struct KS<int>;\ntemplate int KS<int>::mt<int>();\n}\n",
    );
    // The enum, the class template (its explicit instantiations are no units of their
    // own here), the `using enum` (a content key named after its enum) and its two
    // shadows.
    assert_eq!(
        kept_names(&r),
        ["legacy::KE", "legacy::KE", "legacy::KS", "legacy::ka", "legacy::kb"]
    );
    assert!(r.out.stay_set.local_kept.is_empty(), "{:?}", local_kept_names(&r));
}

/// `254r-cxx/c12_kept_shapes_in_rebuilt_root/pre/gen/k.h`.
const C12_K: &str = "#pragma once\nnamespace other { int o; }\n\
namespace legacy {\n\
static union { int kau; };\n\
struct { int ksf; } kso;\n\
namespace { union { int kau2; }; int kl; using namespace ::other; using ::other::o; }\n\
struct KB { int b; };\n\
struct KD : KB { using KB::b; };\n\
enum class KE { ka, kb };\n\
using enum KE;\n\
template <class T> struct KS { template <class U> int mt() { return 0; } };\n\
template struct KS<int>;\n\
template int KS<int>::mt<int>();\n\
extern \"C\" { int kc(); }\n\
}\n";

/// Class B differential (design 254r §3.2): the same text once as a rebuilt root and once
/// as an owned opening whose units are all pinned (`stay @<unit id>` for every owned unit
/// of the header) gives the same `kept` and `local_kept` keys, except the `using enum`'s
/// own content key and its two shadows, which only a rebuilt root writes (ledger row 73).
/// Both images verify.
#[test]
fn own_g_rebuilt_root_kept_equals_owned_all_stayers_kept() {
    let a = |hdr: &str| {
        format!(
            "#include \"{hdr}\"\nnamespace legacy {{ int mv() {{ return $(kau|legacy::kau) + (int)$(KE|legacy::KE)::ka; }} }}\n\
             int main() {{ return $(legacy::mv|legacy::mv)(); }}\n"
        )
    };
    let a_gen = a("gen/k.h");
    let files = [("gen/k.h", C12_K), ("a.cpp", a_gen.as_str())];
    let rb = run("own_g_c12_rebuilt", &files, &one("a.cpp"), "");
    assert_no_refusal(&rb);
    assert!(!rb.stays("legacy::mv()"), "{}", rb.summary());

    let a_own = a("k.h");
    let files = [("k.h", C12_K), ("a.cpp", a_own.as_str())];
    let obs = one("a.cpp");
    let fx = Fixture::build("own_g_c12_owned", &files, &obs);
    let k_h = fx.path("k.h");
    let mut policy = String::new();
    for ex in &fx.extracted {
        for (blob, _) in ex.blobs.values() {
            let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) else { continue };
            if blob.file != k_h {
                continue;
            }
            let fact = OwnershipFact::from_bytes(pl).unwrap();
            for e in fact.entities.iter().filter(|e| e.is_unit && !e.dependency) {
                let _ = writeln!(policy, "stay @{}", e.key);
            }
            for e in fact.local.iter().filter(|e| e.is_unit && !e.dependency) {
                let _ = writeln!(policy, "stay @{}", slip_model::migrate::local_unit_key(&e.key, &blob.file));
            }
        }
    }
    let ow = converge_fx("own_g_c12_owned", fx, &policy);
    check_images("own_g_c12_owned", &ow, &obs, &policy);
    assert!(!ow.stays("legacy::mv()"), "{}", ow.summary());
    assert!(ow.dispositions("k.h").iter().all(|d| *d == STAY), "{}", ow.summary());

    let set = |v: &[Digest]| v.iter().copied().collect::<BTreeSet<Digest>>();
    let (kept_rb, kept_ow) = (set(&rb.out.stay_set.kept), set(&ow.out.stay_set.kept));
    let names = names_by_key(&rb.fx);
    let only_rb: Vec<String> =
        kept_rb.difference(&kept_ow).map(|k| names.get(k).cloned().unwrap_or_default()).collect();
    assert_eq!(only_rb, ["legacy::KE", "legacy::ka", "legacy::kb"], "the using enum's units");
    let raw = |v: &[slip_model::migrate::LocalResident]| {
        v.iter().map(|l| l.key).collect::<BTreeSet<Digest>>()
    };
    let (local_rb, local_ow) = (raw(&rb.out.stay_set.local_kept), raw(&ow.out.stay_set.local_kept));
    // The using-declaration's shadow in the unnamed namespace: the rebuilt root writes it
    // as a TU-local ownership entity (`local_kept` by `(key, file)`); the owned path writes
    // no ownership entity for a shadow, so its `MembersFact` key (already scoped) reaches
    // `kept` by key. Same unit, both enumerated; a pre-existing owned-path export shape
    // (reported with fix round 2), not an enumerator difference.
    let shadow: Vec<Digest> = local_rb.difference(&local_ow).copied().collect();
    assert_eq!(shadow.len(), 1, "{:?}", local_kept_names(&rb));
    assert_eq!(names[&shadow[0]], "legacy::(anonymous namespace)::o");
    assert!(local_ow.is_subset(&local_rb));
    let scoped_shadow = slip_model::migrate::local_unit_key(&shadow[0], &k_h);
    let ow_names = names_by_key(&ow.fx);
    let only_ow: BTreeSet<String> = kept_ow
        .difference(&kept_rb)
        .map(|k| {
            if *k == scoped_shadow {
                "<scoped shadow>".to_owned()
            } else {
                ow_names.get(k).cloned().unwrap_or_else(|| format!("?{k}"))
            }
        })
        .collect();
    // `kc` has C language linkage: in a rebuilt file it is read-only (P1, R2.2,
    // `c_linkage_in_rebuilt`), so only the owned side keeps it.
    assert_eq!(
        only_ow,
        ["<scoped shadow>".to_owned(), "legacy::kc()".to_owned()].into_iter().collect()
    );
}
