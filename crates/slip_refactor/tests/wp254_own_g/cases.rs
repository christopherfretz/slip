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
    let mut opts =
        FoldOptions::new(r.fx.rule.clone(), r.fx.ownership.clone(), Wraps::Wired, Derived::Wired);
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
        reasons.contains(&StayReason::S1gGenerated) && !reasons.contains(&StayReason::S1Dependency),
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
                    m.insert(
                        slip_model::migrate::local_unit_key(&ent.key, &blob.file),
                        ent.name.clone(),
                    );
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
            let n =
                by.get(&l.key).cloned().unwrap_or_else(|| format!("?{}", &l.key.to_string()[..8]));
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

/// The §1.3 macro rows whose binding token is spelled in the macro's file: `(row, the
/// macro header's text after `#pragma once`, the owned invocation)`.
const MACRO_ROWS: [(&str, &str, &str); 4] = [
    ("c01", "#define DEF_Q int legacy::q() { return 1; }\n", "DEF_Q"),
    ("c02", "#define LNS legacy::\n", "int LNS q() { return 1; }"),
    ("c03", "#define DEFN(n) int legacy::n() { return 1; }\n", "DEFN(q)"),
    ("c07a", "#define DEFP(a) int a##cy::q() { return 1; }\n", "DEFP(lega)"),
];

/// Class A variant probes (design 254r §6 A): every macro row of §1.3 with its macro
/// reached only through `-include`, and nested one level (an owned macro whose body is
/// the invocation): `S1g` each, `mv` moves, verified.
#[test]
fn own_g_rebuilt_macro_rows_forced_and_nested_stay_s1g() {
    for (row, macros, invocation) in MACRO_ROWS {
        let m = format!("#pragma once\n{macros}");
        let a = a_cpp(None, "", invocation);
        let files = [("api.h", API), ("gen/m.h", m.as_str()), ("a.cpp", a.as_str())];
        let obs: &[(&str, &[&str])] = &[("a.cpp", &["-include", "gen/m.h"])];
        let r = run(&format!("own_g_{row}_forced"), &files, obs, "");
        assert_no_refusal(&r);
        assert_s1g(&r, "legacy::q()");
        assert!(!r.stays("legacy::mv()"), "{row} forced: {}", r.summary());

        let a = a_cpp(Some("gen/m.h"), &format!("#define WRAP {invocation}\n"), "WRAP");
        let files = [("api.h", API), ("gen/m.h", m.as_str()), ("a.cpp", a.as_str())];
        let r = run(&format!("own_g_{row}_nested"), &files, &one("a.cpp"), "");
        assert_no_refusal(&r);
        assert_s1g(&r, "legacy::q()");
        assert!(!r.stays("legacy::mv()"), "{row} nested: {}", r.summary());
    }
}

/// Class A variant probes, read-only twins (design 254r §1.3, last paragraph): the same
/// rows with the macro in a read-only header, included, forced and nested. Where the
/// name `q` is spelled in the read-only body (c01, c07a) P1 decides first: `S1`. Where
/// only the qualifier is (c02, c03: c10, c10b) the answer is WP-249's K2 refusal; this
/// round asserts only that nothing is `S1g` or `S1` (the move's declarator is not
/// rewritten until WP-249, so no image is checked).
/// One include shape of a row: name, header to include, extra macro text,
/// invocation and observer arguments.
type Shape<'a> = (&'a str, Option<&'a str>, String, &'a str, &'a [&'a str]);

#[test]
fn own_g_readonly_macro_rows_are_s1_or_not_held() {
    for (row, macros, invocation) in MACRO_ROWS {
        let m = format!("#pragma once\n{macros}");
        let name_in_body = matches!(row, "c01" | "c07a");
        let forced: &[&str] = &["-include", "dep/m.h"];
        let shapes: [Shape<'_>; 3] = [
            ("included", Some("dep/m.h"), String::new(), invocation, &[]),
            ("forced", None, String::new(), invocation, forced),
            ("nested", Some("dep/m.h"), format!("#define WRAP {invocation}\n"), "WRAP", &[]),
        ];
        for (shape, hdr, extra, text, args) in shapes {
            let tag = format!("own_g_ro_{row}_{shape}");
            let a = a_cpp(hdr, &extra, text);
            let files = [("api.h", API), ("dep/m.h", m.as_str()), ("a.cpp", a.as_str())];
            let obs: &[(&str, &[&str])] = &[("a.cpp", args)];
            let r = if name_in_body {
                run(&tag, &files, obs, "")
            } else {
                converge(&tag, &files, obs, "")
            };
            let reasons = r.reasons("legacy::q()");
            if name_in_body {
                assert_eq!(reasons, vec![StayReason::S1Dependency], "{tag}: {}", r.summary());
            } else {
                assert!(
                    !reasons.contains(&StayReason::S1gGenerated)
                        && !reasons.contains(&StayReason::S1Dependency),
                    "{tag}: {reasons:?}\n{}",
                    r.summary()
                );
            }
            assert!(!r.stays("legacy::mv()"), "{tag}: {}", r.summary());
            assert_eq!(count(&r.out, "m4.fold.generated_held"), 0, "{tag}");
        }
    }
}

/// Class A/E variant probes of c11: the macro-spelled openings reached through
/// `-include`, and nested one level (`#define WRAP GEN_DECLS`): `g` and `h` are `S1g`,
/// no refusal.
#[test]
fn own_g_rebuilt_macro_spelled_opening_forced_and_nested() {
    let a_h = C11_A_H.replace("#include \"gen/m.h\"\n", "");
    let files = [("gen/m.h", C11_GEN), ("a.h", a_h.as_str()), ("a.cpp", C11_A_CPP)];
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-include", "gen/m.h"])];
    let r = run("own_g_c11_forced", &files, obs, "");
    assert_no_refusal(&r);
    assert_s1g_released(&r, "legacy::g()");
    assert_s1g_released(&r, "legacy::h()");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());

    let a_h = C11_A_H.replace("GEN_DECLS\n", "#define WRAP GEN_DECLS\nWRAP\n");
    let files = [("gen/m.h", C11_GEN), ("a.h", a_h.as_str()), ("a.cpp", C11_A_CPP)];
    let r = run("own_g_c11_nested", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert_s1g_released(&r, "legacy::g()");
    assert_s1g_released(&r, "legacy::h()");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
}

/// c11's read-only twin (design 254r §1.3): `g`'s name is in the read-only body (P1:
/// `S1`); `h` (defined here, so a mover) has its own name owned inside a
/// read-only-spelled opening: the existing `macro_body` block refusal, whose pin keeps
/// it.
#[test]
fn own_g_readonly_macro_spelled_opening() {
    let a_h = C11_A_H.replace("gen/m.h", "dep/m.h").replace(
        "namespace LEGACY_NAME { int h(); }",
        "namespace LEGACY_NAME { inline int h() { return 3; } }",
    );
    let files = [("dep/m.h", C11_GEN), ("a.h", a_h.as_str()), ("a.cpp", C11_A_CPP)];
    let r = run("own_g_c11_ro", &files, &one("a.cpp"), "");
    assert!(r.reasons("legacy::g()").contains(&StayReason::S1Dependency), "{}", r.summary());
    assert!(r.stays("legacy::h()"), "{}", r.summary());
    assert!(!r.reasons("legacy::h()").contains(&StayReason::S1gGenerated), "{}", r.summary());
    assert!(
        r.refused(0, "a.h", BlockRefusalKind::MacroBody),
        "macro_body on the opening:\n{}",
        r.summary()
    );
    assert_eq!(count(&r.out, "m4.fold.generated_held"), 0);
}

/// Class A probe (B-qual through a specialization or instantiation target): written at
/// TU scope in a rebuilt file, qualified through `--from`, the template owned. The
/// qualifier is the binding token, spelled in the rebuilt file, so the template is
/// `S1g` (Kiln's `SpecTarget` row names the primary template, not the specialization:
/// found by this probe, fix round 2). Two shapes: a class explicit instantiation and a
/// class explicit specialization (its own unit, `S1g`; the template follows it by
/// `S7Primary`). (A function template's explicit instantiation has no
/// declaration of its own in the ownership walk, here or in round 1: reported with fix
/// round 2 as a pre-existing gap; its post fails to compile, so verify rejects it.)
#[test]
fn own_g_rebuilt_tu_scope_spec_target_stays_s1g() {
    let api = "#pragma once\nnamespace legacy {\n\
               template <class T> struct KT { int v() { return 1; } };\n\
               template <class T> int kf(T) { return 2; }\nint mv();\n}\n";
    let shapes = [
        ("inst", "template struct legacy::KT<int>;\n", "legacy::KT"),
        (
            "spec",
            "template <> struct legacy::KT<char> { int v() { return 3; } };\n",
            "legacy::KT<char>",
        ),
    ];
    for (shape, inc, held) in shapes {
        let files = [
            ("api.h", api),
            ("gen/inst.inc", inc),
            (
                "a.cpp",
                "#include \"api.h\"\n#include \"gen/inst.inc\"\n\
                 namespace legacy { int mv() { return 2; } }\n\
                 int main() { return $(legacy::KT|legacy::KT)<int>{}.v() + $(legacy::kf|legacy::kf)(1) + $(legacy::mv|legacy::mv)(); }\n",
            ),
        ];
        let r = run(&format!("own_g_tu_{shape}"), &files, &one("a.cpp"), "");
        assert_no_refusal(&r);
        if shape == "spec" {
            // Its text is in the rebuilt file, which no `MembersFact` covers: under
            // `Wired` it is MF-F1's fail-closed `unit_unknown` until derived edits exist
            // (as every unit written in a rebuilt file), so only `Unwired` is asserted.
            assert_eq!(r.reasons(held), vec![StayReason::S1gGenerated], "{}", r.summary());
            assert!(r.out.stay_set.kept.contains(&r.fx.key(held)), "{}", r.summary());
        } else {
            assert_s1g(&r, held);
        }
        // The specialization's template stays with it (`S7Primary`).
        assert!(r.stays("legacy::KT"), "{shape}: {}", r.summary());
        assert!(!r.stays("legacy::mv()"), "{shape}: {}", r.summary());
        assert_eq!(count(&r.out, "m4.fold.generated_held"), 1, "{shape}");
    }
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

/// The constructs of `254r-cxx/c12_kept_shapes_in_rebuilt_root/pre/gen/k.h`, without
/// their enclosing opening.
const C12_BODY: &str = "static union { int kau; };\n\
struct { int ksf; } kso;\n\
namespace { union { int kau2; }; int kl; using namespace ::other; using ::other::o; }\n\
struct KB { int b; };\n\
struct KD : KB { using KB::b; };\n\
enum class KE { ka, kb };\n\
using enum KE;\n\
template <class T> struct KS { template <class U> int mt() { return 0; } };\n\
template struct KS<int>;\n\
template int KS<int>::mt<int>();\n\
extern \"C\" { int kc(); }\n";

/// `C12_BODY` inside `open` … `close` (`c12_text("namespace legacy {", "}")` is the
/// `254r-cxx/c12` header).
fn c12_text(open: &str, close: &str) -> String {
    format!("#pragma once\nnamespace other {{ int o; }}\n{open}\n{C12_BODY}{close}\n")
}

/// What the class B differential found: the `kept` names only the rebuilt root exports,
/// the `kept` names only the owned all-stayers block exports (a key that is the owned
/// file's `local_unit_key` of a rebuilt-side `local_kept` entry is named `<scoped> name`),
/// and the `local_kept` names only the rebuilt side has.
#[derive(Debug, PartialEq, Eq)]
struct Differential {
    only_rebuilt: Vec<String>,
    only_owned: BTreeSet<String>,
    local_only_rebuilt: Vec<String>,
}

/// Design 254r §3.2 / §7.2: `k_text` once as a rebuilt root (`gen/k.h`) and once as an
/// owned header (`k.h`) whose every owned unit is pinned (`stay @<unit id>`), each with
/// `a(header)` as `a.cpp`. The rebuilt image is checked by clang and (verify target)
/// `slip verify`; the owned twin, the reference the key sets are compared with, by clang
/// only, and every opening of the owned header stays. (The owned twin's verify verdict is
/// the owned path's, outside WP-254: `not_verified` by the known classes
/// `using_enum_unkept` (ledger row 73) and `c_linkage_stayer`, and by the TU-local
/// using-shadow exported to `kept` by its scoped key, a pre-existing owned-path defect
/// reported with fix round 2.)
fn differential(tag: &str, k_text: &str, a: &dyn Fn(&str) -> String) -> Differential {
    let a_gen = a("gen/k.h");
    let files = [("gen/k.h", k_text), ("a.cpp", a_gen.as_str())];
    let rb = run(&format!("{tag}_rebuilt"), &files, &one("a.cpp"), "");
    assert_no_refusal(&rb);

    let a_own = a("k.h");
    let files = [("k.h", k_text), ("a.cpp", a_own.as_str())];
    let obs = one("a.cpp");
    let owned_tag = format!("{tag}_owned");
    let fx = Fixture::build(&owned_tag, &files, &obs);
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
                let key = slip_model::migrate::local_unit_key(&e.key, &blob.file);
                let _ = writeln!(policy, "stay @{key}");
            }
        }
    }
    let ow = converge_fx(&owned_tag, fx, &policy);
    check_compiles(&owned_tag, &ow, &obs);
    assert!(ow.dispositions("k.h").iter().all(|d| *d == STAY), "{}", ow.summary());

    let set = |v: &[Digest]| v.iter().copied().collect::<BTreeSet<Digest>>();
    let (kept_rb, kept_ow) = (set(&rb.out.stay_set.kept), set(&ow.out.stay_set.kept));
    let raw = |v: &[slip_model::migrate::LocalResident]| {
        v.iter().map(|l| l.key).collect::<BTreeSet<Digest>>()
    };
    let (local_rb, local_ow) = (raw(&rb.out.stay_set.local_kept), raw(&ow.out.stay_set.local_kept));
    assert!(local_ow.is_subset(&local_rb), "{:?}", local_kept_names(&ow));
    let names_rb = names_by_key(&rb.fx);
    let names_ow = names_by_key(&ow.fx);
    let name = |m: &BTreeMap<Digest, String>, k: &Digest| {
        m.get(k).cloned().unwrap_or_else(|| format!("?{k}"))
    };
    let local_only: Vec<Digest> = local_rb.difference(&local_ow).copied().collect();
    let scoped: BTreeMap<Digest, Digest> =
        local_only.iter().map(|k| (slip_model::migrate::local_unit_key(k, &k_h), *k)).collect();
    let mut only_rebuilt: Vec<String> =
        kept_rb.difference(&kept_ow).map(|k| name(&names_rb, k)).collect();
    only_rebuilt.sort();
    let only_owned: BTreeSet<String> = kept_ow
        .difference(&kept_rb)
        .map(|k| match scoped.get(k) {
            Some(raw) => format!("<scoped> {}", name(&names_rb, raw)),
            None => name(&names_ow, k),
        })
        .collect();
    let mut local_only_rebuilt: Vec<String> =
        local_only.iter().map(|k| name(&names_rb, k)).collect();
    local_only_rebuilt.sort();
    Differential { only_rebuilt, only_owned, local_only_rebuilt }
}

fn names(v: &[&str]) -> BTreeSet<String> {
    v.iter().map(|s| (*s).to_owned()).collect()
}

/// Class B differential (design 254r §3.2, §7.2): `254r-cxx/c12`'s header once as a
/// rebuilt root and once as an owned opening whose units are all pinned gives the same
/// `kept` and `local_kept` keys, except:
/// - the `using enum`'s own content key and its two shadows, which only a rebuilt root
///   writes (ledger row 73, `UsingEnumShadows::Written`);
/// - `kc`, with C language linkage: in a rebuilt file it is read-only (P1, R2.2,
///   `c_linkage_in_rebuilt`), so only the owned side keeps it;
/// - the using-declaration's shadow `o` in the unnamed namespace: both enumerate it, but
///   the owned path writes no ownership entity for a shadow, so its `MembersFact` key
///   (already the file's `local_unit_key`) reaches `kept` by key, where the rebuilt root
///   exports it to `local_kept` by `(key, file)`. A pre-existing owned-path export defect
///   (verify finds the shadow stale on the owned twin), reported with fix round 2; not
///   an enumerator difference.
///
/// The rebuilt image verifies.
#[test]
fn own_g_rebuilt_root_kept_equals_owned_all_stayers_kept() {
    let a = |hdr: &str| {
        format!(
            "#include \"{hdr}\"\nnamespace legacy {{ int mv() {{ return $(kau|legacy::kau) + (int)$(KE|legacy::KE)::ka; }} }}\n\
             int main() {{ return $(legacy::mv|legacy::mv)(); }}\n"
        )
    };
    let d = differential("own_g_c12", &c12_text("namespace legacy {", "}"), &a);
    assert_eq!(
        d,
        Differential {
            only_rebuilt: vec!["legacy::KE".into(), "legacy::ka".into(), "legacy::kb".into()],
            only_owned: names(&["<scoped> legacy::(anonymous namespace)::o", "legacy::kc()"]),
            local_only_rebuilt: vec!["legacy::(anonymous namespace)::o".into()],
        }
    );
}

/// Class B variant probes (design 254r §6 B): `c12`'s constructs in a nested namespace,
/// in a linkage specification and in an unnamed namespace, each as a rebuilt root and as
/// an owned all-stayers block. The differences are exactly those of the namespace-scope
/// differential, in each placement.
#[test]
fn own_g_rebuilt_root_kept_differential_variants() {
    let nested = |hdr: &str| {
        format!(
            "#include \"{hdr}\"\nnamespace legacy {{ namespace inner {{ int mv() {{ return $(kau|legacy::inner::kau) + (int)$(KE|legacy::inner::KE)::ka; }} }} }}\n\
             int main() {{ return $(legacy::inner::mv|legacy::inner::mv)(); }}\n"
        )
    };
    let d = differential(
        "own_g_c12_nested",
        &c12_text("namespace legacy { namespace inner {", "} }"),
        &nested,
    );
    assert_eq!(
        d,
        Differential {
            only_rebuilt: vec![
                "legacy::inner::KE".into(),
                "legacy::inner::ka".into(),
                "legacy::inner::kb".into()
            ],
            only_owned: names(&[
                "<scoped> legacy::inner::(anonymous namespace)::o",
                "legacy::inner::kc()"
            ]),
            local_only_rebuilt: vec!["legacy::inner::(anonymous namespace)::o".into()],
        },
        "nested namespace"
    );

    let flat = |hdr: &str| {
        format!(
            "#include \"{hdr}\"\nnamespace legacy {{ int mv() {{ return $(kau|legacy::kau) + (int)$(KE|legacy::KE)::ka; }} }}\n\
             int main() {{ return $(legacy::mv|legacy::mv)(); }}\n"
        )
    };
    let d = differential(
        "own_g_c12_linkage",
        &c12_text("namespace legacy { extern \"C++\" {", "} }"),
        &flat,
    );
    assert_eq!(
        d,
        Differential {
            only_rebuilt: vec!["legacy::KE".into(), "legacy::ka".into(), "legacy::kb".into()],
            only_owned: names(&["<scoped> legacy::(anonymous namespace)::o", "legacy::kc()"]),
            local_only_rebuilt: vec!["legacy::(anonymous namespace)::o".into()],
        },
        "linkage specification"
    );

    let unnamed = |hdr: &str| {
        format!(
            "#include \"{hdr}\"\nnamespace legacy {{ int mv() {{ return 1; }} }}\n\
             int main() {{ return $(legacy::mv|legacy::mv)(); }}\n"
        )
    };
    // Without `extern "C" { int kc(); }`: in an unnamed namespace the owned path's
    // `MembersFact` records no unit for it, so pinning it is the fold's `unit_unknown`
    // (pre-existing, owned path; reported with fix round 2).
    let text = c12_text("namespace legacy { namespace {", "} }")
        .replace("extern \"C\" { int kc(); }\n", "");
    let d = differential("own_g_c12_unnamed", &text, &unnamed);
    assert_eq!(
        d,
        Differential {
            only_rebuilt: vec![],
            only_owned: names(&[
                "<scoped> legacy::(anonymous namespace)::(anonymous namespace)::o"
            ]),
            // TU-local here: the `using enum`'s units are `local_kept`.
            local_only_rebuilt: vec![
                "legacy::(anonymous namespace)::(anonymous namespace)::o".into(),
                "legacy::(anonymous namespace)::KE".into(),
                "legacy::(anonymous namespace)::ka".into(),
                "legacy::(anonymous namespace)::kb".into(),
            ],
        },
        "unnamed namespace"
    );
}
