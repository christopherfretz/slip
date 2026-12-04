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
/// `S7Primary`, and from fix round 3 is also `S1g` itself: the specialization's
/// `SpecTarget` row binds it). (A function template's explicit instantiation, a gap of
/// fix round 2, is held from fix round 3 by the row walk:
/// `own_g_rebuilt_fn_template_explicit_instantiation_stays_s1g`.)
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
        // Fix round 3 (254r2 §2.2 rule (a)): the explicit specialization's `SpecTarget`
        // row binds `legacy::KT` through the rebuilt `legacy::`, so the primary is held
        // `S1g` as well (beside `S7Primary`): two held entities, not one.
        let held_n = if shape == "spec" { 2 } else { 1 };
        if shape == "spec" {
            assert!(r.reasons("legacy::KT").contains(&StayReason::S1gGenerated), "{}", r.summary());
        }
        assert_eq!(count(&r.out, "m4.fold.generated_held"), held_n, "{shape}");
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
    differential_with(tag, k_text, &[], a)
}

/// [`differential`] with more files of the header's side: each `(name, text)` of
/// `extra` is written as `gen/<name>` beside the rebuilt root and as `<name>` beside the
/// owned twin, and `{D}` in `k_text` or in an extra text is `gen/` or empty
/// accordingly. The owned twin pins every owned unit of `k.h` and of the extras.
fn differential_with(
    tag: &str,
    k_text: &str,
    extra: &[(&str, &str)],
    a: &dyn Fn(&str) -> String,
) -> Differential {
    let side = |dir: &str| -> Vec<(String, String)> {
        let mut v = vec![(format!("{dir}k.h"), k_text.replace("{D}", dir))];
        v.extend(extra.iter().map(|(n, t)| (format!("{dir}{n}"), t.replace("{D}", dir))));
        v
    };
    let a_gen = a("gen/k.h");
    let mut files = side("gen/");
    files.push(("a.cpp".to_owned(), a_gen));
    let rb = run(&format!("{tag}_rebuilt"), &as_refs(&files), &one("a.cpp"), "");
    assert_no_refusal(&rb);

    let a_own = a("k.h");
    let mut files = side("");
    let pinned: Vec<String> = files.iter().map(|(n, _)| n.clone()).collect();
    files.push(("a.cpp".to_owned(), a_own));
    let files = as_refs(&files);
    let obs = one("a.cpp");
    let owned_tag = format!("{tag}_owned");
    let fx = Fixture::build(&owned_tag, &files, &obs);
    let k_h = fx.path("k.h");
    let pinned: Vec<_> = pinned.iter().map(|n| fx.path(n)).collect();
    let mut policy = String::new();
    for ex in &fx.extracted {
        for (blob, _) in ex.blobs.values() {
            let Some(pl) = blob.row(FACT_KIND_OWNERSHIP) else { continue };
            if !pinned.contains(&blob.file) {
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
    // Fix round 3 (design 254r2 §3, T-B1): the matrix's other placements. Nested,
    // unnamed and linkage-specification placements are
    // `own_g_rebuilt_root_kept_differential_variants`; these are the rest, each with
    // exactly the named differences of the direct placement (in the included file
    // without the TU-local unnamed constructs, see `kept_matrix_more_placements`; an
    // explicit instantiation writes only its template's unit: no difference).
    let want = |p: &str| -> Differential {
        let q = if p == "macro_nested" { "legacy::inner" } else { "legacy" };
        match p {
            "instantiation" => Differential {
                only_rebuilt: vec![],
                only_owned: BTreeSet::new(),
                local_only_rebuilt: vec![],
            },
            "included" => Differential {
                only_rebuilt: vec![format!("{q}::KE"), format!("{q}::ka"), format!("{q}::kb")],
                only_owned: names(&["legacy::kc()"]),
                local_only_rebuilt: vec![],
            },
            _ => Differential {
                only_rebuilt: vec![format!("{q}::KE"), format!("{q}::ka"), format!("{q}::kb")],
                only_owned: [
                    format!("<scoped> {q}::(anonymous namespace)::o"),
                    format!("{q}::kc()"),
                ]
                .into_iter()
                .collect(),
                local_only_rebuilt: vec![format!("{q}::(anonymous namespace)::o")],
            },
        }
    };
    for (placement, d) in kept_matrix_more_placements() {
        assert_eq!(d, want(placement), "{placement}");
    }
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

// ===================================================================================
// Fix round 3 (design 254r2, `docs/design/notes/254r2-own-g.md`): bindings from Kiln's
// declarative rows (§2.2, class A/E), one opening class (§2.3, class E), one derivation
// of a member's units (§3, class B). The C++ of each shape is `254r2-own-g/cxx/`.

/// What the real pipeline (`migrate_driver::run_case`: fold, plan with H-M, reduce,
/// apply) did with a case, and clang's verdict on its applied post image.
struct Pipeline {
    post: BTreeMap<String, Vec<u8>>,
    fold_error: Option<String>,
    accepted: Option<bool>,
    refusals: Vec<String>,
    post_ok: bool,
    report: String,
}

impl Pipeline {
    /// Fails closed (review 254c's `ok_or_closed`): the run stops, the set is not
    /// accepted, or the post does not compile, which `slip verify` rejects. (The driver's
    /// `plan_unit` requalifies no use site, so a mover's outside uses alone make a post
    /// that does not compile: this is the "never accepted" half only, and each such test
    /// also asserts the fold's answer.)
    fn closed(&self) -> bool {
        self.fold_error.is_some() || self.accepted == Some(false) || !self.post_ok
    }

    /// The applied post image of `rel`.
    fn post(&self, rel: &str) -> &str {
        std::str::from_utf8(&self.post[rel]).unwrap()
    }

    fn why(&self) -> String {
        format!(
            "fold_error={:?} accepted={:?} refusals={:?} post_ok={}\n{}",
            self.fold_error, self.accepted, self.refusals, self.post_ok, self.report
        )
    }
}

/// Runs `files` (no `$(…)` marks) through [`common::migrate_driver::run_case`] with the
/// `test.txt` list lines `lists`, then has clang check each of `tus` on the pre image and
/// on the applied post image.
fn pipeline(tag: &str, files: &[(&str, &str)], lists: &str, tus: &[&str]) -> Pipeline {
    pipeline_with(tag, files, lists, tus, &[], None)
}

/// [`pipeline`] with observer arguments and a policy.
fn pipeline_with(
    tag: &str,
    files: &[(&str, &str)],
    lists: &str,
    tus: &[&str],
    args: &[&str],
    policy: Option<&str>,
) -> Pipeline {
    let case = common::work_root().join(format!("own-g-pipeline-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&case);
    for (rel, text) in files {
        let p = case.join("pre").join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, text).unwrap();
    }
    let mut t = String::from("run: migrate --from legacy --to acme\nstate: verified\n");
    t.push_str(lists);
    if !args.is_empty() {
        let _ = writeln!(t, "args: {}", args.join(" "));
    }
    if let Some(p) = policy {
        std::fs::write(case.join("policy.txt"), p).unwrap();
        t.push_str("policy: policy.txt\n");
    }
    for tu in tus {
        let _ = writeln!(t, "tu: {tu}");
    }
    std::fs::write(case.join("test.txt"), t).unwrap();
    let r = common::migrate_driver::run_case(&case).unwrap_or_else(|e| panic!("{tag}: {e}"));
    let post_dir = case.join("applied");
    let mut report = String::new();
    for (rel, bytes) in &r.actual_post {
        let p = post_dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        let _ = writeln!(report, "--- {rel}\n{}", String::from_utf8_lossy(bytes));
    }
    let cc = compiler();
    let mut post_ok = true;
    for tu in tus {
        let (ok, d) = clang(&cc, &case.join("pre"), tu, args);
        assert!(ok, "{tag}: the pre image of {tu} does not compile: {d}");
        let (ok, d) = clang(&cc, &post_dir, tu, args);
        post_ok &= ok;
        report.push_str(&d);
    }
    let p = Pipeline {
        post: r.actual_post.clone(),
        fold_error: r.fold_error.clone(),
        accepted: r.edit_set.as_ref().map(|e| e.state == slip_model::editset::SetState::Accepted),
        refusals: r.rendered_refusals.iter().cloned().collect(),
        post_ok,
        report,
    };
    let _ = std::fs::remove_dir_all(&case);
    p
}

/// `files` with every `$(spelled|name)` mark replaced by its spelling, for
/// [`pipeline`].
fn plain(files: &[(&str, &str)]) -> Vec<(String, String)> {
    files.iter().map(|&(rel, text)| (rel.to_owned(), strip_marks(text).0)).collect()
}

fn as_refs(v: &[(String, String)]) -> Vec<(&str, &str)> {
    v.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect()
}

const FR_API: &str = "#pragma once\nnamespace legacy { int fr(int); int mv(); }\n";
const FR_A: &str = "#include \"gen/f.h\"\n\
                    namespace legacy { int fr(int x) { return x; } int mv() { return 2; } }\n\
                    int main() { return $(legacy::fr|legacy::fr)(1) + $(legacy::mv|legacy::mv)(); }\n";

/// One friend shape of §2.2: `(tag, api.h, the befriending class text written in the
/// rebuilt file, the entity held, a.cpp)`.
type FriendShape = (&'static str, &'static str, &'static str, &'static str, &'static str);

const T_API: &str = "#pragma once\nnamespace legacy { template <class T> int kf(T) { return 2; } \
                     template <class T> struct KT { int m() { return 0; } }; \
                     struct S { int m(); }; int mv(); }\n";
const T_A_MID: &str = "namespace legacy { int S::m() { return 1; } int mv() { return 2; } }\n\
                       int main() { return $(legacy::kf|legacy::kf)(1) + $(legacy::KT|legacy::KT)<int>{}.m() + \
                       $(legacy::S|legacy::S){}.m() + $(legacy::mv|legacy::mv)(); }\n";

fn t_a(header: &str) -> String {
    format!("#include \"api.h\"\n#include \"{header}\"\n{T_A_MID}")
}

/// The friend shapes (design 254r2 §2.2's rows; `cxx/d01`, `d08`, `d09`, `d09b`).
fn friend_shapes() -> Vec<(String, String, String, &'static str, String)> {
    let rows: [FriendShape; 8] = [
        ("tu_class", FR_API, "struct G { friend int legacy::fr(int); };", "legacy::fr(int)", FR_A),
        (
            "tu_class_template",
            FR_API,
            "template <class T> struct GT { friend int legacy::fr(int); };",
            "legacy::fr(int)",
            FR_A,
        ),
        (
            "other_ns_class",
            FR_API,
            "namespace other { struct G { friend int ::legacy::fr(int); }; }",
            "legacy::fr(int)",
            FR_A,
        ),
        ("friend_class", T_API, "struct G { friend struct legacy::S; };", "legacy::S", ""),
        ("friend_member", T_API, "struct G { friend int legacy::S::m(); };", "legacy::S", ""),
        (
            "dependent_friend_member",
            T_API,
            "template <class T> struct G { friend int legacy::KT<T>::m(); };",
            "legacy::KT",
            "",
        ),
        (
            "dependent_friend_fn",
            T_API,
            "template <class T> struct G { friend int legacy::kf<T>(T); };",
            "legacy::kf",
            "",
        ),
        (
            "friend_template_specialization",
            T_API,
            "struct G { friend int legacy::kf<int>(int); };",
            "legacy::kf",
            "",
        ),
    ];
    rows.iter()
        .map(|&(tag, api, class, held, a)| {
            let a = if a.is_empty() { t_a("gen/f.h") } else { a.to_owned() };
            let g = format!("#pragma once\n#include \"api.h\"\n{class}\n");
            (tag.to_owned(), api.to_owned(), g, held, a)
        })
        .collect()
}

/// MF-1 (review 254c, class A/E) and its variants: a qualified friend written in a
/// rebuilt file names an owned entity through `legacy::`; the binding token is the
/// friend's qualifier, spelled in the rebuilt file, so the entity stays `S1g` (a move
/// leaves `legacy::fr` undeclared in the untouched rebuilt text). Every shape: no
/// refusal, the rebuilt file byte-identical, the post verified, `Wired` releases it.
#[test]
fn own_g_rebuilt_qualified_friend_stays_s1g() {
    for (tag, api, g, held, a) in friend_shapes() {
        let files = [("api.h", api.as_str()), ("gen/f.h", g.as_str()), ("a.cpp", a.as_str())];
        let r = run(&format!("own_g_fr3_friend_{tag}"), &files, &one("a.cpp"), "");
        assert_no_refusal(&r);
        assert_s1g_released(&r, held);
        assert!(!r.stays("legacy::mv()"), "{tag}: {}", r.summary());
        assert_eq!(post(&r, "gen/f.h"), g, "{tag}: the rebuilt file is never edited");
    }
}

/// The same friend shapes, each written by a rebuilt macro (`gen/m.h`) expanded in an
/// owned class: the qualifier token is spelled in the rebuilt macro body.
#[test]
fn own_g_rebuilt_qualified_friend_by_rebuilt_macro_stays_s1g() {
    for (tag, api, g, held, a) in friend_shapes() {
        let class = g.lines().nth(2).unwrap();
        // `struct G { friend …; };` -> `#define FRIEND friend …;` and `struct G { FRIEND };`
        let open = class.find("friend").unwrap();
        let close = class[open..].find(';').unwrap() + open + 1;
        let m = format!("#pragma once\n#define FRIEND {}\n", &class[open..close]);
        let owned = format!(
            "#pragma once\n#include \"api.h\"\n#include \"gen/m.h\"\n{}FRIEND{}\n",
            &class[..open],
            &class[close..]
        );
        let a = a.replace("#include \"gen/f.h\"", "#include \"f.h\"");
        let files = [
            ("api.h", api.as_str()),
            ("gen/m.h", m.as_str()),
            ("f.h", owned.as_str()),
            ("a.cpp", a.as_str()),
        ];
        let r = run(&format!("own_g_fr3_friend_mac_{tag}"), &files, &one("a.cpp"), "");
        assert_no_refusal(&r);
        assert_s1g_released(&r, held);
        assert!(!r.stays("legacy::mv()"), "{tag}: {}", r.summary());
        assert_eq!(post(&r, "gen/m.h"), m, "{tag}: the rebuilt file is never edited");
    }
}

/// SF-3 (review 254c) and its variants: an explicit instantiation at TU scope in a
/// rebuilt file, qualified through `legacy::` (`cxx/d02`, `d02b`, `d02c`). Kiln's
/// `SpecTarget` row is held by the translation unit; the row walk sees it anyway.
#[test]
fn own_g_rebuilt_fn_template_explicit_instantiation_stays_s1g() {
    let api_v = "#pragma once\nnamespace legacy { template <class T> int kf(T) { return 2; } \
                 template <class T> struct KT { int m() { return 0; } }; \
                 struct S { int m(); }; template <class T> T kv = T(1); int mv(); }\n";
    let shapes: [(&str, &str, &str); 6] = [
        ("explicit_args", "template int legacy::kf<int>(int);\n", "legacy::kf"),
        ("deduced", "template int legacy::kf(int);\n", "legacy::kf"),
        ("extern", "extern template int legacy::kf<long>(long);\n", "legacy::kf"),
        ("variable_template", "template int legacy::kv<int>;\n", "legacy::kv"),
        ("class_template", "template struct legacy::KT<int>;\n", "legacy::KT"),
        ("member_of_class_template", "template int legacy::KT<long>::m();\n", "legacy::KT"),
    ];
    for (tag, inc, held) in shapes {
        let a = t_a("gen/inst.inc");
        let files = [("api.h", api_v), ("gen/inst.inc", inc), ("a.cpp", a.as_str())];
        let r = run(&format!("own_g_fr3_inst_{tag}"), &files, &one("a.cpp"), "");
        assert_no_refusal(&r);
        assert_s1g_released(&r, held);
        assert!(!r.stays("legacy::mv()"), "{tag}: {}", r.summary());
        assert_eq!(post(&r, "gen/inst.inc"), inc, "{tag}: the rebuilt file is never edited");
    }
}

/// `cxx/d03`: unqualified explicit instantiations inside a rebuilt root of templates
/// declared in an owned opening (held before this round too; pinned).
#[test]
fn own_g_rebuilt_unqualified_instantiation_in_rebuilt_root_stays_s1g() {
    let inc = "namespace legacy { template int kf<int>(int); template struct KT<int>; }\n";
    let a = t_a("gen/inst.h");
    let files = [("api.h", T_API), ("gen/inst.h", inc), ("a.cpp", a.as_str())];
    let r = run("own_g_fr3_d03", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert_s1g_released(&r, "legacy::kf");
    assert_s1g_released(&r, "legacy::KT");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    assert_eq!(post(&r, "gen/inst.h"), inc);
}

/// `cxx/d06`: a rebuilt fragment `int legacy::S::m() {}` included inside an owned
/// opening. The opening's name is owned, but the fragment's own `legacy::` is rebuilt
/// text: `S` stays `S1g` (a move needs every binding token editable), `mv` moves, and
/// the owned block splits around the `#include`.
#[test]
fn own_g_rebuilt_fragment_qualified_through_from_in_owned_opening_stays_s1g() {
    let api = "#pragma once\nnamespace legacy { struct S { int m(); }; int mv(); }\n";
    let frag = "int legacy::S::m() { return 2; }\n";
    let a = "#include \"api.h\"\nnamespace legacy {\n#include \"gen/frag.inc\"\nint mv() { return 1; }\n}\n\
             int main() { return $(legacy::S|legacy::S){}.m() + $(legacy::mv|legacy::mv)(); }\n";
    let files = [("api.h", api), ("gen/frag.inc", frag), ("a.cpp", a)];
    let r = run("own_g_fr3_d06", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert_s1g_released(&r, "legacy::S");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    assert_eq!(post(&r, "gen/frag.inc"), frag);
}

/// `cxx/d07`: a definition in a rebuilt file qualified through a namespace alias
/// (`int L::q() {}`, `namespace L = legacy;`). Its first component is a reference, not a
/// binding token (K2, WP-249, owns it): nothing is `S1g`, and the run is never accepted
/// with a broken post.
#[test]
fn own_g_alias_qualified_definition_is_not_bqual() {
    let files = [
        ("api.h", "#pragma once\nnamespace legacy { int q(); int mv(); }\nnamespace L = legacy;\n"),
        ("gen/q.inc", "int L::q() { return 1; }\n"),
        (
            "a.cpp",
            "#include \"api.h\"\n#include \"gen/q.inc\"\nnamespace legacy { int mv() { return 2; } }\n\
             int main() { return $(legacy::q|legacy::q)() + $(legacy::mv|legacy::mv)(); }\n",
        ),
    ];
    let r = converge("own_g_fr3_d07", &files, &one("a.cpp"), "");
    assert!(!r.reasons("legacy::q()").contains(&StayReason::S1gGenerated), "{}", r.summary());
    assert_eq!(count(&r.out, "m4.fold.generated_held"), 0, "{}", r.summary());
    let p = plain(&files);
    let d = pipeline("own_g_fr3_d07", &as_refs(&p), "rebuilt: gen\n", &["a.cpp"]);
    assert!(d.closed(), "{}", d.why());
}

/// A definition in a rebuilt file whose qualifier is found through a using-directive
/// (`using namespace legacy; int S::m() {}`): no `--from` component is written, so no
/// row binds it (a reference, K2's): nothing is `S1g`, never accepted broken.
#[test]
fn own_g_using_directive_found_qualifier_is_not_bqual() {
    let files = [
        ("api.h", "#pragma once\nnamespace legacy { struct S { int m(); }; int mv(); }\n"),
        ("gen/m.inc", "using namespace legacy;\nint S::m() { return 1; }\n"),
        (
            "a.cpp",
            "#include \"api.h\"\n#include \"gen/m.inc\"\nnamespace legacy { int mv() { return 2; } }\n\
             int main() { return $(legacy::S|legacy::S){}.m() + $(legacy::mv|legacy::mv)(); }\n",
        ),
    ];
    let r = converge("own_g_fr3_usingdir", &files, &one("a.cpp"), "");
    assert!(!r.reasons("legacy::S").contains(&StayReason::S1gGenerated), "{}", r.summary());
    assert_eq!(count(&r.out, "m4.fold.generated_held"), 0, "{}", r.summary());
    let p = plain(&files);
    let d = pipeline("own_g_fr3_usingdir", &as_refs(&p), "rebuilt: gen\n", &["a.cpp"]);
    assert!(d.closed(), "{}", d.why());
}

const Q_TAIL: &str = "namespace legacy { int mv() { return 2; } }\n\
                      int main() { return $(legacy::q|legacy::q)() + $(legacy::mv|legacy::mv)(); }\n";

/// SF-5 (review 254c's M18 probe): a qualifier that is a macro argument is spelled where
/// the argument is written, through any number of macros: an owned argument through two
/// rebuilt macros is owned text (not `S1g`; never accepted broken), an argument written
/// in a rebuilt body and passed through owned macros is rebuilt text (`S1g`, the post
/// compiles), and a token pasted by an owned macro from rebuilt arguments is the owned
/// macro's (not `S1g`).
#[test]
fn own_g_arg_through_two_rebuilt_macros_spelled_at_spelling() {
    let rows: [(&str, &str, &str, &str, bool); 4] = [
        (
            "two_rebuilt_owned_arg",
            "#define INNER(n) int n::q() { return 1; }\n#define OUTER(n) INNER(n)\n",
            "",
            "OUTER(legacy)",
            false,
        ),
        (
            "arg_written_in_rebuilt_body",
            "#define CALLQ DEFQ(legacy)\n",
            "#define DEFQ(ns) int ns::q() { return 1; }\n",
            "CALLQ",
            true,
        ),
        (
            "arg_in_rebuilt_body_two_owned",
            "#define CALLQ OUT2(legacy)\n",
            "#define IN2(ns) int ns::q() { return 1; }\n#define OUT2(ns) IN2(ns)\n",
            "CALLQ",
            true,
        ),
        (
            "pasted_by_owned_from_rebuilt_args",
            "#define CALLP CATQ(lega, cy)\n",
            "#define CATQ(a, b) int a##b::q() { return 1; }\n",
            "CALLP",
            false,
        ),
    ];
    for (tag, gtxt, owned, inv, s1g) in rows {
        let m_h = format!("#pragma once\n{gtxt}");
        let a_cpp = format!("#include \"api.h\"\n#include \"gen/m.h\"\n{owned}{inv}\n{Q_TAIL}");
        let files = [("api.h", API), ("gen/m.h", m_h.as_str()), ("a.cpp", a_cpp.as_str())];
        let t = format!("own_g_fr3_arg_{tag}");
        if s1g {
            // Rendered, clang-checked and (verify target) verified.
            let r = run(&t, &files, &one("a.cpp"), "");
            assert_no_refusal(&r);
            assert_s1g_released(&r, "legacy::q()");
            assert!(!r.stays("legacy::mv()"), "{tag}: {}", r.summary());
            assert_eq!(post(&r, "gen/m.h"), m_h, "{tag}");
        } else {
            let r = converge(&t, &files, &one("a.cpp"), "");
            let got = r.reasons("legacy::q()");
            assert!(!got.contains(&StayReason::S1gGenerated), "{tag}: {}", r.summary());
            let p = plain(&files);
            let d = pipeline(&t, &as_refs(&p), "rebuilt: gen\n", &["a.cpp"]);
            assert!(d.closed(), "{tag}: {}", d.why());
        }
    }
}

/// SF-5 (review 254c's M19 probe): a two-component `--from` (`a::legacy`) with one
/// binding token rebuilt and one owned. Any rebuilt binding token holds: `S1g`.
#[test]
fn own_g_two_component_from_mixed_binding_stays_s1g() {
    let rule = MigrateRule::parse("a::legacy", "acme").unwrap();
    let shapes = [
        (
            "inner_rebuilt",
            "#pragma once\n#define LEG legacy\n",
            "#pragma once\n#include \"gen/m.h\"\nnamespace a { namespace LEG { inline int g() { return 1; } } }\n\
             namespace a { namespace legacy { inline int mv() { return 2; } } }\n",
        ),
        (
            "outer_rebuilt",
            "#pragma once\n#define OUTA a\n",
            "#pragma once\n#include \"gen/m.h\"\nnamespace OUTA { namespace legacy { inline int g() { return 1; } } }\n\
             namespace a { namespace legacy { inline int mv() { return 2; } } }\n",
        ),
        (
            "nested_def_rebuilt_inner",
            "#pragma once\n#define LEG legacy\n",
            "#pragma once\n#include \"gen/m.h\"\nnamespace a::LEG { inline int g() { return 1; } }\n\
             namespace a { namespace legacy { inline int mv() { return 2; } } }\n",
        ),
    ];
    for (tag, gtxt, a_h) in shapes {
        let files = [
            ("gen/m.h", gtxt),
            ("a.h", a_h),
            (
                "a.cpp",
                "#include \"a.h\"\nint main() { return $(a::legacy::g|a::legacy::g)() + $(a::legacy::mv|a::legacy::mv)(); }\n",
            ),
        ];
        let t = format!("own_g_fr3_two_{tag}");
        let obs = one("a.cpp");
        let r = converge_fx(&t, Fixture::build_rule(&t, &rule, &files, &obs), "");
        assert_no_refusal(&r);
        assert!(
            r.reasons("a::legacy::g()").contains(&StayReason::S1gGenerated),
            "{tag}: {}",
            r.summary()
        );
        assert!(!r.stays("a::legacy::mv()"), "{tag}: {}", r.summary());
    }
}

/// Fix round 3, own variant of SF-5 for B-qual (design 254r2 §2.2; kills "a row holds
/// only if every qualifier token is rebuilt"): a qualified definition at TU scope under
/// a two-component `--from` (`a::legacy`) whose qualifier is written half by a rebuilt
/// macro, half in the owned file, with no enclosing opening. Any rebuilt binding token
/// holds: `S1g`.
#[test]
fn own_g_two_component_from_mixed_qualifier_stays_s1g() {
    let rule = MigrateRule::parse("a::legacy", "acme").unwrap();
    let shapes = [
        ("inner_rebuilt", "#pragma once\n#define LEG legacy\n", "int a::LEG::g() { return 1; }\n"),
        (
            "outer_rebuilt",
            "#pragma once\n#define OUTA a\n",
            "int OUTA::legacy::g() { return 1; }\n",
        ),
    ];
    let a_h = "#pragma once\nnamespace a { namespace legacy { int g(); inline int mv() { return 2; } } }\n";
    for (tag, gtxt, def) in shapes {
        let a_cpp = format!(
            "#include \"gen/m.h\"\n#include \"a.h\"\n{def}\
             int main() {{ return $(a::legacy::g|a::legacy::g)() + $(a::legacy::mv|a::legacy::mv)(); }}\n"
        );
        let files = [("gen/m.h", gtxt), ("a.h", a_h), ("a.cpp", a_cpp.as_str())];
        let t = format!("own_g_fr3_twoq_{tag}");
        let obs = one("a.cpp");
        let r = converge_fx(&t, Fixture::build_rule(&t, &rule, &files, &obs), "");
        assert_no_refusal(&r);
        assert!(
            r.reasons("a::legacy::g()").contains(&StayReason::S1gGenerated),
            "{tag}: {}",
            r.summary()
        );
        assert!(!r.stays("a::legacy::mv()"), "{tag}: {}", r.summary());
    }
}

/// Fix round 3 (design 254r2 §3, M31 per call site): an anonymous union's object is a
/// unit `member_units` writes at every traversal site that can see one. A
/// namespace-scope anonymous union is always TU-local.
///
/// - Pass 3a's `#include` site (the union in a file included inside the opening) and
///   Pass 3b's foreign site (the union's two ends in different files, MF-G1: recorded
///   at its home in `x.h`): the unit's id is scoped by another file than the opening's,
///   so the extract fails closed (`unnamed_scope`, design 232r §3.1, pre-existing).
///   Without the object's unit nothing is recorded there and the extract would go on.
/// - Pass 3a's direct site with the union's members in an included file (both ends in
///   `x.h`): the object stays by policy, is extracted as one TU-local unnamed unit, and
///   is exported to `local_kept`, never to `kept`; the image is checked (`run`).
#[test]
fn own_g_anon_union_object_unit_at_include_and_foreign_sites() {
    let m = "#include \"x.h\"\nint use() { return $(legacy::au) + $(legacy::moved_fn)(); }\n";
    let tail = "inline int moved_fn() { return 7; }\n}\n";

    let x = format!("#pragma once\nnamespace legacy {{\n#include \"u.inc\"\n{tail}");
    let include = vec![("x.h", x), ("u.inc", "static union { int au; float af; };\n".to_owned())];
    let x = format!(
        "#pragma once\nnamespace legacy {{\n#include \"u_open.inc\"\nint au; float af;\n\
         #include \"u_close.inc\"\n{tail}"
    );
    let foreign = vec![
        ("x.h", x),
        ("u_open.inc", "static union {\n".to_owned()),
        ("u_close.inc", "};\n".to_owned()),
    ];
    for (tag, mut files) in [("include", include), ("foreign", foreign)] {
        files.push(("m.cpp", m.to_owned()));
        let refs: Vec<(&str, &str)> =
            files.iter().map(|(rel, text)| (*rel, text.as_str())).collect();
        let err = Fixture::try_build(&format!("own_g_fr3_au_{tag}"), &refs, &one("m.cpp"))
            .err()
            .unwrap_or_else(|| {
                panic!("{tag}: a TU-local unnamed unit of another file fails closed")
            });
        assert!(err.contains("unnamed_scope"), "{tag}: {err}");
    }

    let x = format!(
        "#pragma once\nnamespace legacy {{\nstatic union {{\n#include \"u.inc\"\n}};\n{tail}"
    );
    let files = [("x.h", x.as_str()), ("u.inc", "int au; float af;\n"), ("m.cpp", m)];
    let r = run("own_g_fr3_au_direct_inc_members", &files, &one("m.cpp"), "stay legacy::au\n");
    assert!(r.stays("legacy::au"), "{}", r.summary());
    let units = extracted_unnamed_units(&r.fx);
    let local: Vec<Digest> =
        units.iter().filter(|u| u.1 & UnnamedUnit::TU_LOCAL != 0).map(|u| u.0).collect();
    assert_eq!(local.len(), 1, "{units:?}");
    assert!(!r.out.stay_set.kept.contains(&local[0]), "{}", r.summary());
    assert!(
        r.out.stay_set.local_kept.iter().any(|lr| lr.key == local[0]),
        "{:?}",
        r.out.stay_set.local_kept
    );
}

/// `plan_unit` (the map, with H-M on every rebuilt root, `check_rebuilt_root_h`) for the
/// observer `main` under the fold output `out`, returning the full [`MigratePlan`].
fn plan_full(
    fx: &Fixture,
    main: &str,
    args: &[&str],
    out: &FoldOutput,
) -> Result<slip_refactor::relocate::MigratePlan, String> {
    let obs = fx.tree.observer(main, "c++20", args);
    let own = fx.ownership.clone();
    let rule = fx.rule.clone();
    let basis = out.basis.clone();
    let parts = out.parts_bytes.clone();
    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                let sites = slip_kiln::sites::Sites::new(unit, &own);
                let fref = |f: FileId| sites.file_ref(f);
                slip_refactor::relocate::plan_unit(
                    unit,
                    &rule,
                    &own,
                    slip_model::hash::content_digest(b"own-g-plan"),
                    &basis,
                    &parts,
                    &fref,
                    &sp,
                )
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .map_err(|e| format!("parse: {e}"))?
        .1
        .expect("unit callback")
}

/// `plan_unit` (the map, with H-M on every rebuilt root, `check_rebuilt_root_h`) for the
/// observer `main` under the fold output `out`.
fn plan(fx: &Fixture, main: &str, args: &[&str], out: &FoldOutput) -> Result<(), String> {
    plan_full(fx, main, args, out).map(|_| ())
}

/// MF-2 (review 254c): an opening written in a rebuilt FILE whose name comes from an
/// owned or a read-only macro (`cxx/d04`). Class `W == Rebuilt` (design 254r2 §2.3):
/// `RebuiltRoot`, so `h2` is `S1g` alone, the plan's H-M agrees with the fact (no
/// `h_violation`), the real pipeline runs, and the rendered post verifies.
fn rebuilt_file_opening_named_by(tag: &str, mac_file: &str, lists: &str) {
    let macro_text = "#pragma once\n#define LNAME legacy\n";
    let g = format!("#pragma once\n#include \"{mac_file}\"\nnamespace LNAME {{ int h2(); }}\n");
    let files = [
        (mac_file, macro_text),
        ("gen/x.h", g.as_str()),
        (
            "a.cpp",
            "#include \"gen/x.h\"\nnamespace legacy { int h2() { return 1; } int mv() { return 2; } }\n\
             int main() { return $(legacy::h2|legacy::h2)() + $(legacy::mv|legacy::mv)(); }\n",
        ),
    ];
    let r = run(tag, &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert_eq!(r.reasons("legacy::h2()"), vec![StayReason::S1gGenerated], "{}", r.summary());
    assert_s1g_released(&r, "legacy::h2()");
    assert!(!r.stays("legacy::mv()"), "{}", r.summary());
    assert_eq!(post(&r, "gen/x.h"), g);
    assert_eq!(post(&r, mac_file), macro_text);
    plan(&r.fx, "a.cpp", &[], &r.out).unwrap_or_else(|e| panic!("{tag}: plan: {e}"));
    let p = plain(&files);
    let d = pipeline(tag, &as_refs(&p), lists, &["a.cpp"]);
    assert!(d.fold_error.is_none(), "{tag}: {}", d.why());
    assert_eq!(d.post("gen/x.h"), g, "{tag}");
}

#[test]
fn own_g_rebuilt_file_opening_named_by_owned_macro_stays_s1g() {
    rebuilt_file_opening_named_by("own_g_fr3_d04_owned", "n.h", "rebuilt: gen\n");
}

#[test]
fn own_g_rebuilt_file_opening_named_by_readonly_macro_stays_s1g() {
    rebuilt_file_opening_named_by("own_g_fr3_d04_ro", "dep/n.h", "rebuilt: gen\nreadonly: dep\n");
}

const OPEN_LEGACY: &str = "#pragma once\n#define OPEN_LEGACY namespace legacy {\n";

/// Review 254b's driver probe: an owned macro writes a rebuilt file's opening and an
/// owned file's (`RebuiltRoot` by `W` in `gen`, `Owned(Uneditable)` in `a.cpp`). Through
/// the real pipeline: no `h_violation`, the post compiles.
#[test]
fn own_g_drv_owned_macro_opens_rebuilt_root() {
    let files = [
        ("own_mac.h", OPEN_LEGACY),
        ("gen/g.h", "#pragma once\n#include \"own_mac.h\"\nOPEN_LEGACY int g(); }\n"),
        (
            "a.cpp",
            "#include \"gen/g.h\"\nOPEN_LEGACY int g() { return 1; } int mv() { return 2; } }\n\
             int main() { return legacy::g() + legacy::mv(); }\n",
        ),
    ];
    let d = pipeline("own_g_fr3_drv_open", &files, "rebuilt: gen\n", &["a.cpp"]);
    assert!(d.fold_error.is_none() && d.post_ok, "{}", d.why());
    assert_eq!(d.post("gen/g.h"), files[1].1);
}

/// The same owned macro used by a mover-only owned block (`b.h`) and by the rebuilt
/// root.
#[test]
fn own_g_drv_owned_macro_shared_with_rebuilt_root_movers_only() {
    let files = [
        ("own_mac.h", OPEN_LEGACY),
        ("gen/g.h", "#pragma once\n#include \"own_mac.h\"\nOPEN_LEGACY int g(); }\n"),
        (
            "b.h",
            "#pragma once\n#include \"own_mac.h\"\nOPEN_LEGACY inline int mv() { return 2; } }\n",
        ),
        (
            "a.cpp",
            "#include \"gen/g.h\"\n#include \"b.h\"\nnamespace legacy { int g() { return 1; } }\n\
             int main() { return legacy::g() + legacy::mv(); }\n",
        ),
    ];
    let d = pipeline("own_g_fr3_drv_shared", &files, "rebuilt: gen\n", &["a.cpp"]);
    assert!(d.fold_error.is_none() && d.post_ok, "{}", d.why());
    assert_eq!(d.post("gen/g.h"), files[1].1);
}

/// What a cell of §2.3's table does to the unit `u` its opening declares.
#[derive(Clone, Copy, Debug)]
enum CellAnswer {
    /// `RebuiltRoot`: `S1g` alone, released under `Wired`.
    S1g,
    /// A unit declared in a read-only file: `S1` (P1), whatever the opening's class.
    S1,
    /// `Owned(Editable)`: planned; `u` moves.
    Moves,
    /// `Owned(Uneditable)`: the `macro_body` block refusal on `h.h`, whose pin keeps `u`.
    MacroBody,
}

/// `own_g_opening_class_table`'s fixtures: `(cell, its answer, files)`, the opening's
/// file last; `u` is declared in the opening and defined in an owned opening of `a.cpp`
/// (a unit whose only text is in a rebuilt file is MF-F1's `unit_unknown` under `Wired`
/// until derived edits exist, so `Wired`'s release is asserted on this shape). `N` is
/// the class of the name token (`legacy`, `LNAME` from `gen/m.h` = rebuilt, from `n.h`
/// = an owned macro body, i.e. uneditable; `nm.inc` = an owned file token included
/// between `namespace` and `{`); `W` is the class of the file holding the opening.
/// One cell: its tag, its answer and its files.
type Cell = (&'static str, CellAnswer, Vec<(&'static str, String)>);

fn cells() -> Vec<Cell> {
    const BODY: &str = "{ int u(); }\n";
    let rb_mac = ("gen/m.h", "#pragma once\n#define LNAME legacy\n".to_owned());
    let ow_mac = ("n.h", "#pragma once\n#define LNAME legacy\n".to_owned());
    let nm = ("nm.inc", "legacy\n".to_owned());
    let by_mac = |m: &str, at: &'static str| {
        (at, format!("#pragma once\n#include \"{m}\"\nnamespace LNAME {BODY}"))
    };
    let by_inc =
        |at: &'static str| (at, format!("#pragma once\nnamespace\n#include \"nm.inc\"\n{BODY}"));
    let plain_at = |at: &'static str| (at, format!("#pragma once\nnamespace legacy {BODY}"));
    vec![
        ("rebuilt_owned", CellAnswer::S1g, vec![rb_mac.clone(), by_mac("gen/m.h", "h.h")]),
        ("rebuilt_rebuilt", CellAnswer::S1g, vec![rb_mac.clone(), by_mac("gen/m.h", "gen/h.h")]),
        ("rebuilt_readonly", CellAnswer::S1, vec![rb_mac, by_mac("gen/m.h", "dep/h.h")]),
        ("editable_owned", CellAnswer::Moves, vec![plain_at("h.h")]),
        ("editable_rebuilt", CellAnswer::S1g, vec![nm.clone(), by_inc("gen/h.h")]),
        ("editable_readonly", CellAnswer::S1, vec![nm, by_inc("dep/h.h")]),
        ("uneditable_owned", CellAnswer::MacroBody, vec![ow_mac.clone(), by_mac("n.h", "h.h")]),
        ("uneditable_rebuilt", CellAnswer::S1g, vec![ow_mac.clone(), by_mac("n.h", "gen/h.h")]),
        ("uneditable_readonly", CellAnswer::S1, vec![ow_mac, by_mac("n.h", "dep/h.h")]),
    ]
}

/// Design 254r2 §2.3 (class E): one fixture per cell of the opening-class table (`N` ×
/// `W`, the `Owned`, `Rebuilt` and `ReadOnly` columns; the `NoFile` column is the unit
/// test `ownership::tests::opening_table_is_the_design_table`), each asserting the
/// unit's reasons: `RebuiltRoot` → `S1g` (no refusal, the rebuilt file byte-identical, the
/// plan's H-M agrees); `Owned(Editable)` → moves; `Owned(Uneditable)` → `macro_body`;
/// Foreign or a read-only file → `S1` (a unit declared in a read-only file is P1's).
#[test]
fn own_g_opening_class_table() {
    for (cell, answer, mut files) in cells() {
        let hdr = files.last().unwrap().0;
        let a = format!(
            "#include \"{hdr}\"\nnamespace legacy {{ int u() {{ return 1; }} }}\n\
             namespace legacy {{ int mv() {{ return 2; }} }}\n\
             int main() {{ return $(legacy::u|legacy::u)() + $(legacy::mv|legacy::mv)(); }}\n"
        );
        files.push(("a.cpp", a));
        let f: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let tag = format!("own_g_fr3_cell_{cell}");
        let r = run(&tag, &f, &one("a.cpp"), "");
        assert!(!r.stays("legacy::mv()"), "{cell}: {}", r.summary());
        match answer {
            CellAnswer::S1g => {
                assert_no_refusal(&r);
                assert_eq!(
                    r.reasons("legacy::u()"),
                    vec![StayReason::S1gGenerated],
                    "{cell}: {}",
                    r.summary()
                );
                assert_s1g_released(&r, "legacy::u()");
                for (rel, text) in &files {
                    if rel.starts_with("gen/") {
                        assert_eq!(&post(&r, rel), text, "{cell}: {rel}");
                    }
                }
                plan(&r.fx, "a.cpp", &[], &r.out).unwrap_or_else(|e| panic!("{cell}: plan: {e}"));
            }
            CellAnswer::S1 => {
                assert_no_refusal(&r);
                assert_eq!(
                    r.reasons("legacy::u()"),
                    vec![StayReason::S1Dependency],
                    "{cell}: {}",
                    r.summary()
                );
            }
            CellAnswer::Moves => {
                assert_no_refusal(&r);
                assert!(!r.stays("legacy::u()"), "{cell}: {}", r.summary());
            }
            CellAnswer::MacroBody => {
                assert!(r.refused(0, hdr, BlockRefusalKind::MacroBody), "{cell}: {}", r.summary());
                assert!(r.stays("legacy::u()"), "{cell}: {}", r.summary());
                assert!(!r.reasons("legacy::u()").contains(&StayReason::S1gGenerated), "{cell}");
            }
        }
        if !matches!(answer, CellAnswer::S1g) {
            assert_eq!(count(&r.out, "m4.fold.generated_held"), 0, "{cell}");
        }
    }
}

/// §2.3's Foreign row, pinned (P1's answer, unchanged by this round): an owned fragment
/// included inside a read-only opening is never planned and never `S1g`: the extract
/// fails closed (`unit_unknown`: a unit under `--from` declared in an owned file that is
/// no member of any opening; SF-G2, `render_sfg2_completeness_fails_closed`), whether
/// or not the read-only file declares the unit too. (Design 254r2 §2.3 says
/// `S1Dependency` here and names this test `…_is_s1`; the run says fail-closed, which
/// the name says; reported with fix round 3.)
#[test]
fn own_g_readonly_file_opening_owned_fragment_fails_closed() {
    let a = "#include \"dep/h.h\"\nnamespace legacy { int mv() { return 2; } }\n\
             int main() { return legacy::u() + legacy::mv(); }\n";
    for (shape, dep) in [
        ("fragment_only", "#pragma once\nnamespace legacy {\n#include \"frag.inc\"\n}\n"),
        (
            "declared_in_dep",
            "#pragma once\nnamespace legacy {\nint u();\n#include \"frag.inc\"\n}\n",
        ),
    ] {
        let files =
            [("frag.inc", "inline int u() { return 1; }\n"), ("dep/h.h", dep), ("a.cpp", a)];
        let e = fold_error(&format!("own_g_fr3_foreign_{shape}"), &files, &one("a.cpp"), "");
        assert!(e.contains("unit_unknown: unit legacy::u()"), "{shape}: {e}");
        assert!(e.contains("recorded as no member of any opening"), "{shape}: {e}");
    }
}

/// §5's variants of `own_g_rebuilt_macro_keyword_only_opening_is_owned_binding`: the
/// keyword from a macro as `inline namespace`, with an attribute, reached by `-include`,
/// and defined in a read-only file. The name token is owned: nothing is `S1g`, an
/// all-movers block moves, a block split by a pin keeps the stayer, the macro's file is
/// byte-identical; rendered and verified, and through the real pipeline (no fold
/// error, the post compiles).
#[test]
fn own_g_keyword_only_opening_variants_are_owned_binding() {
    // (tag, macro file, its definition, `#include` it from a.h, observer arguments)
    let rows: [(&str, &str, &str, bool, &[&str]); 4] = [
        ("inline", "gen/m.h", "#define NS inline namespace\n", true, &[]),
        (
            "attribute",
            "gen/m.h",
            "#define NS namespace __attribute__((visibility(\"default\")))\n",
            true,
            &[],
        ),
        ("forced", "gen/m.h", "#define NS namespace\n", false, &["-include", "gen/m.h"]),
        ("readonly", "dep/m.h", "#define NS namespace\n", true, &[]),
    ];
    for (tag, mf, def, inc, args) in rows {
        let mac = format!("#pragma once\n{def}");
        let inc = if inc { format!("#include \"{mf}\"\n") } else { String::new() };
        let a_h = format!(
            "#pragma once\n{inc}NS legacy {{ inline int k() {{ return 1; }} inline int k2() {{ return 2; }} }}\n"
        );
        // An inline namespace's members are named without it (`k()`), as review 254c's
        // probe found; a policy names them so.
        let (a_cpp, k, k2, stay) = if tag == "inline" {
            (
                "#include \"a.h\"\nint main() { return $(legacy::k|k)() + $(legacy::k2|k2)(); }\n",
                "k()",
                "k2()",
                "stay k\n",
            )
        } else {
            (
                "#include \"a.h\"\nint main() { return $(legacy::k|legacy::k)() + $(legacy::k2|legacy::k2)(); }\n",
                "legacy::k()",
                "legacy::k2()",
                "stay legacy::k\n",
            )
        };
        let files = [(mf, mac.as_str()), ("a.h", a_h.as_str()), ("a.cpp", a_cpp)];
        let obs: &[(&str, &[&str])] = &[("a.cpp", args)];
        let t = format!("own_g_fr3_kw_{tag}");
        let r = run(&t, &files, obs, "");
        assert_no_refusal(&r);
        assert!(!r.stays(k) && !r.stays(k2), "{tag}: {}", r.summary());
        assert_eq!(count(&r.out, "m4.fold.generated_held"), 0, "{tag}");
        assert_eq!(post(&r, mf), mac, "{tag}");

        let r = run(&format!("{t}_split"), &files, obs, stay);
        assert_no_refusal(&r);
        assert_eq!(r.reasons(k), vec![StayReason::S3Policy], "{tag}: {}", r.summary());
        assert!(!r.stays(k2), "{tag}: {}", r.summary());
        assert_eq!(post(&r, mf), mac, "{tag}");

        let lists =
            if mf.starts_with("dep/") { "rebuilt: gen\nreadonly: dep\n" } else { "rebuilt: gen\n" };
        let owned_files = plain(&files);
        for (sub, pol) in [("movers", None), ("split", Some(stay))] {
            let d = pipeline_with(
                &format!("{t}_{sub}"),
                &as_refs(&owned_files),
                lists,
                &["a.cpp"],
                args,
                pol,
            );
            assert!(d.fold_error.is_none(), "{tag} {sub}: {}", d.why());
            assert_eq!(d.post(mf), mac, "{tag} {sub}");
        }
    }
}

/// T-B1's placements beyond the direct one and those of
/// `own_g_rebuilt_root_kept_differential_variants` (design 254r2 §3): `c12`'s
/// constructs in a file included inside the opening, in a nested opening written by one
/// macro call, and explicit instantiations (in the root) of templates declared in
/// another opening; each as a rebuilt root and as an owned all-stayers opening.
fn kept_matrix_more_placements() -> Vec<(&'static str, Differential)> {
    let flat = |hdr: &str| {
        format!(
            "#include \"{hdr}\"\nnamespace legacy {{ int mv() {{ return $(kau|legacy::kau) + (int)$(KE|legacy::KE)::ka; }} }}\n\
             int main() {{ return $(legacy::mv|legacy::mv)(); }}\n"
        )
    };
    let nested = |hdr: &str| {
        format!(
            "#include \"{hdr}\"\nnamespace legacy {{ namespace inner {{ int mv() {{ return $(kau|legacy::inner::kau) + (int)$(KE|legacy::inner::KE)::ka; }} }} }}\n\
             int main() {{ return $(legacy::inner::mv|legacy::inner::mv)(); }}\n"
        )
    };
    let inst = |hdr: &str| {
        format!(
            "#include \"{hdr}\"\nnamespace legacy {{ int mv() {{ return $(KS|legacy::KS)<int>{{}}.mt<int>() + $(kf|legacy::kf)(1) + $(kv|legacy::kv)<int>; }} }}\n\
             int main() {{ return $(legacy::mv|legacy::mv)(); }}\n"
        )
    };
    let ke_only = |hdr: &str| {
        format!(
            "#include \"{hdr}\"\nnamespace legacy {{ int mv() {{ return (int)$(KE|legacy::KE)::ka; }} }}\n\
             int main() {{ return $(legacy::mv|legacy::mv)(); }}\n"
        )
    };
    let mut out = Vec::new();
    // In a file included inside the opening, without `c12`'s TU-local unnamed units (the
    // `static` anonymous union, the unnamed namespace): the owned twin of those fails
    // closed (`unnamed_scope`, design 232r §3.1: a TU-local unit of an opening whose id
    // is scoped by the included file), so they have no reference to compare with here;
    // the rebuilt root with the whole `c12` body is rendered and verified below.
    let body = C12_BODY.replace("static union { int kau; };\n", "").replace(
        "namespace { union { int kau2; }; int kl; using namespace ::other; using ::other::o; }\n",
        "",
    );
    let k = "#pragma once\nnamespace other { int o; }\nnamespace legacy {\n#include \"{D}body.inc\"\n}\n";
    out.push((
        "included",
        differential_with("own_g_fr3_c12_inc", k, &[("body.inc", body.as_str())], &ke_only),
    ));
    let files = [
        (
            "gen/k.h",
            "#pragma once\nnamespace other { int o; }\nnamespace legacy {\n#include \"gen/body.inc\"\n}\n",
        ),
        ("gen/body.inc", C12_BODY),
        ("a.cpp", &flat("gen/k.h")),
    ];
    let r = run("own_g_fr3_c12_inc_whole", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    let k = format!(
        "#pragma once\nnamespace other {{ int o; }}\n#define OPEN_NESTED namespace legacy {{ namespace inner {{\nOPEN_NESTED\n{C12_BODY}}} }}\n"
    );
    out.push(("macro_nested", differential("own_g_fr3_c12_mac", &k, &nested)));
    let t = "#pragma once\nnamespace legacy {\n\
             template <class T> struct KS { template <class U> int mt() { return 0; } };\n\
             template <class T> int kf(T) { return 1; }\n\
             template <class T> T kv = T(1);\n}\n";
    let k = "#pragma once\n#include \"{D}t.h\"\nnamespace legacy {\n\
             template struct KS<int>;\ntemplate int KS<int>::mt<int>();\n\
             template int kf<int>(int);\ntemplate int kv<int>;\n}\n";
    out.push(("instantiation", differential_with("own_g_fr3_c12_inst", k, &[("t.h", t)], &inst)));
    out
}

/// `r`'s basis with every stay entry removed (`kept` and `local_kept` too, which
/// `entries` must hold): under it, every unit H-M judges moves.
fn emptied_stay(r: &Done) -> FoldOutput {
    let empty =
        slip_model::migrate::StaySetPart { entries: vec![], kept: vec![], local_kept: vec![] };
    let bytes = empty.to_bytes();
    let mut out = r.out.clone();
    out.basis.stay_set = slip_model::hash::content_digest(&bytes);
    out.parts_bytes.insert(out.basis.stay_set, bytes);
    out
}

/// [`slip_refactor::relocate::blocks::rebuilt_root_unit_sets`] for `main` under `out`'s
/// basis.
fn unit_sets(
    fx: &Fixture,
    main: &str,
    out: &FoldOutput,
) -> slip_refactor::relocate::blocks::RebuiltRootUnitSets {
    let obs = fx.tree.observer(main, "c++20", &[]);
    let own = fx.ownership.clone();
    let rule = fx.rule.clone();
    let root = out.basis.clone();
    let parts = out.parts_bytes.clone();
    std::thread::Builder::new()
        .stack_size(slip_digest::STACK_SIZE)
        .spawn(move || {
            let mut opts = ParseOptions::default();
            opts.pp_record = true;
            opts.written = true;
            slip_kiln::parse_observer_with(&obs, slip_model::Phase::Map, 1, opts, |unit| {
                let sp = |f: FileId| unit.real_path(f).map_or_else(Vec::new, <[u8]>::to_vec);
                let mut basis = slip_model::migrate::BasisLookup::new(&root, &parts);
                slip_refactor::relocate::blocks::rebuilt_root_unit_sets(
                    unit, &rule, &own, &mut basis, &sp,
                )
            })
        })
        .unwrap()
        .join()
        .unwrap()
        .expect("parse")
        .1
        .expect("unit callback")
        .expect("unit sets")
}

/// T-B2 (design 254r2 §3, §6, R4; coordinator ruling on fix round 3): on the `c12`
/// fixture as a rebuilt root, the units H-M visits at plan time are exactly the units the
/// fact's enumerator (`rebuilt_root_units`) gives: one derivation. (Fix round 3 found
/// H-M's own walk skipped the anonymous-union objects, the content-keyed units and the
/// using-shadows: 10 of 18. H-M now iterates the enumerator.)
#[test]
fn own_g_h_check_units_equal_rebuilt_root_units() {
    let k = c12_text("namespace legacy {", "}");
    let a = "#include \"gen/k.h\"\nnamespace legacy { int mv() { return $(kau|legacy::kau) + (int)$(KE|legacy::KE)::ka; } }\n\
             int main() { return $(legacy::mv|legacy::mv)(); }\n";
    let files = [("gen/k.h", k.as_str()), ("a.cpp", a)];
    let r = converge("own_g_fr3_tb2", &files, &one("a.cpp"), "");
    let sets = unit_sets(&r.fx, "a.cpp", &emptied_stay(&r));
    assert_eq!(sets.h, sets.enumerated, "H-M visits the enumerator's units");
    assert_eq!(sets.h_unjudged, sets.enumerated_unjudged);
    assert_eq!((sets.enumerated.len(), sets.enumerated_unjudged), (18, 0));
    // The same under the converged basis (H-M's iteration does not depend on σ).
    assert_eq!(unit_sets(&r.fx, "a.cpp", &r.out), sets);
}

/// The unit kinds H-M's own walk skipped before the T-B2 ruling (fix round 3), each
/// alone in a rebuilt root: an anonymous union's object, a using-declaration's
/// using-shadow (`o`), a `using enum`'s shadows (`ka`) and content key, a
/// using-directive's content key.
const H_KINDS: [(&str, &str); 4] = [
    ("anon_union", "static union { int kau; };"),
    ("using_shadow", "using ::other::o;"),
    ("using_enum", "enum class KE { ka }; using enum KE;"),
    ("using_directive", "using namespace ::other;"),
];

/// The placements of an `H_KINDS` body in the rebuilt root `gen/k.h` (and, for
/// `include`, the file it includes): written directly, through an `#include` inside the
/// opening, through a macro, nested one namespace deeper.
fn h_placement(place: &str, body: &str) -> (String, Option<String>) {
    let pre = "#pragma once\nnamespace other { int o; }\n";
    match place {
        "direct" => (format!("{pre}namespace legacy {{\n{body}\n}}\n"), None),
        "include" => (
            format!("{pre}namespace legacy {{\n#include \"gen/body.inc\"\n}}\n"),
            Some(format!("{body}\n")),
        ),
        "macro" => (format!("{pre}#define UNITS {body}\nnamespace legacy {{\nUNITS\n}}\n"), None),
        "nested" => (format!("{pre}namespace legacy {{ namespace inner {{\n{body}\n}} }}\n"), None),
        _ => unreachable!("{place}"),
    }
}

/// The mover list of an `h_violation` message (after "moving unit(s): ").
fn h_movers(e: &str) -> Vec<String> {
    let (_, list) = e.split_once("moving unit(s): ").unwrap_or(("", ""));
    let mut v: Vec<String> = list.split(", ").map(str::to_owned).collect();
    v.sort();
    v
}

/// T-B2 (coordinator ruling on fix round 3, R4): each unit kind H-M's own walk skipped,
/// alone in a rebuilt root, written directly, through an `#include`, through a macro and
/// one namespace deeper. Converged, the plan holds (every unit is a kept stayer); under
/// the same basis with nothing staying, the plan fails closed with `h_violation` naming
/// every unit the enumerator gives (as many movers as units, each by name:
/// [`h_kind_movers`]), never accepted. Before the ruling, the anonymous-union object, the shadows and the
/// content keys raised none.
#[test]
fn own_g_h_violation_per_skipped_unit_kind() {
    let a = "#include \"gen/k.h\"\nnamespace legacy { int mv() { return 0; } }\n\
             int main() { return $(legacy::mv|legacy::mv)(); }\n";
    for (kind, body) in H_KINDS {
        for place in ["direct", "include", "macro", "nested"] {
            let tag = format!("{kind}/{place}");
            let (k, inc) = h_placement(place, body);
            let mut files = vec![("gen/k.h", k.as_str()), ("a.cpp", a)];
            if let Some(inc) = &inc {
                files.push(("gen/body.inc", inc.as_str()));
            }
            let r = converge(&format!("own_g_tb2_{kind}_{place}"), &files, &one("a.cpp"), "");
            assert_no_refusal(&r);
            plan(&r.fx, "a.cpp", &[], &r.out).unwrap_or_else(|e| panic!("{tag}: {e}"));
            let empty = emptied_stay(&r);
            let sets = unit_sets(&r.fx, "a.cpp", &empty);
            assert_eq!(sets.h, sets.enumerated, "{tag}");
            assert_eq!((sets.h_unjudged, sets.enumerated_unjudged), (0, 0), "{tag}");
            let e = plan(&r.fx, "a.cpp", &[], &empty).expect_err(&tag);
            assert!(
                e.starts_with("h_violation: broken plan: rebuilt root opening at ")
                    && e.contains("/gen/k.h:"),
                "{tag}: {e}"
            );
            let movers = h_movers(&e);
            assert_eq!(movers.len(), sets.enumerated.len(), "{tag}: {e}");
            let ns = if place == "nested" { "legacy::inner::" } else { "legacy::" };
            let want: Vec<String> =
                h_kind_movers(kind).iter().map(|m| format!("{ns}{m}")).collect();
            assert_eq!(movers, want, "{tag}");
        }
    }
}

/// The units H-M names as moving for each `H_KINDS` body alone in a rebuilt root with
/// nothing staying, relative to the enclosing namespace: the anonymous union's record
/// and its object; the using-declaration and its using-shadow; the enum, the `using
/// enum`'s content key and its using-shadow `ka`; the using-directive's content key.
fn h_kind_movers(kind: &str) -> &'static [&'static str] {
    match kind {
        "anon_union" => &["(anonymous union)", "(unnamed)"],
        "using_shadow" => &["o", "o"],
        "using_enum" => &["KE", "KE", "ka"],
        "using_directive" => &["(unnamed)"],
        _ => unreachable!("{kind}"),
    }
}

/// T-B2 (coordinator ruling, step 2): a unit of a rebuilt root the enumerator cannot key
/// (here an indeterminate key: a class template whose requires-clause has a lambda) is
/// one H-M cannot judge. It is never skipped: the plan fails closed with `h_unjudged`
/// naming it, under the converged basis and with nothing staying. Directly, through an
/// `#include`, through a macro and one namespace deeper.
#[test]
fn own_g_h_unjudged_keyless_unit_in_rebuilt_root() {
    let a = "#include \"gen/k.h\"\nnamespace legacy { int mv() { return 0; } }\n\
             int main() { return $(legacy::mv|legacy::mv)(); }\n";
    let body = "template <class T> requires ([] { return true; }()) struct KR {};";
    for place in ["direct", "include", "macro", "nested"] {
        let (k, inc) = h_placement(place, body);
        let mut files = vec![("gen/k.h", k.as_str()), ("a.cpp", a)];
        if let Some(inc) = &inc {
            files.push(("gen/body.inc", inc.as_str()));
        }
        let r = converge(&format!("own_g_tb2_keyless_{place}"), &files, &one("a.cpp"), "");
        let sets = unit_sets(&r.fx, "a.cpp", &r.out);
        assert_eq!(sets.h, sets.enumerated, "{place}");
        assert_eq!((sets.h_unjudged, sets.enumerated_unjudged), (1, 1), "{place}");
        for out in [r.out.clone(), emptied_stay(&r)] {
            let e = plan(&r.fx, "a.cpp", &[], &out).expect_err(place);
            assert!(
                e.starts_with("h_unjudged: broken plan: rebuilt root opening at ")
                    && e.contains("/gen/k.h:")
                    && e.contains(&format!(
                        "holds 1 unit(s) H-M cannot judge: legacy::{}KR (indeterminate: \
                         unaccounted key/cycle)",
                        if place == "nested" { "inner::" } else { "" }
                    )),
                "{place}: {e}"
            );
        }
    }
}

// ===================================================================================
// WP-271 (WP-254 review follow-ups): SF-1 (`UsingDecl` pin), N-4 (`collect_block_movers`
// via `member_units` + owned-opening variant probes), R7 (`PpRecord::spelled_in`).

/// WP-271 SF-1 (kills MR2): a `using legacy::k;` declaration in a rebuilt file (`gen/f.h`)
/// has role `RefRole::UsingDecl`, which is a reference (design 195-K), NOT a declarative
/// binding (design 254r2 §2.2). `legacy::k()` is NOT held as `S1g`; both `k` and `mv` move
/// cleanly, and the driver's plan is accepted (class X post: the untouched `using legacy::k;`
/// reference in `gen/f.h` is K2's / WP-249's, so clang rejects the post). Under MR2 (making
/// `RefRole::UsingDecl` declarative), `legacy::k()` becomes `S1gGenerated`, `generated_held`
/// becomes 1, and the driver plan is NOT accepted (`api.h`/`a.cpp` become Mixed under
/// `Wraps::Unwired`).
#[test]
fn own_g_rebuilt_using_declaration_is_a_reference_not_a_binding() {
    let api = "#pragma once\nnamespace legacy { inline int k(); int mv(); }\n";
    let gen_f =
        "#pragma once\n#include \"api.h\"\nusing legacy::k;\ninline int g() { return k(); }\n";
    let a = "#include \"gen/f.h\"\n\
             namespace legacy { inline int k() { return 1; } int mv() { return 2; } }\n\
             int main() { return g() + $(legacy::mv|legacy::mv)(); }\n";
    let files = [("api.h", api), ("gen/f.h", gen_f), ("a.cpp", a)];

    let r = converge("own_g_wp271_sf1_using_decl", &files, &one("a.cpp"), "");
    assert_no_refusal(&r);
    assert!(
        !r.reasons("legacy::k()").contains(&StayReason::S1gGenerated),
        "using-declaration must not hold legacy::k() as S1g:\n{}",
        r.summary()
    );
    assert!(!r.stays("legacy::k()"), "legacy::k() must move:\n{}", r.summary());
    assert!(!r.stays("legacy::mv()"), "legacy::mv() must move:\n{}", r.summary());
    assert_eq!(count(&r.out, "m4.fold.generated_held"), 0, "{}", r.summary());

    let p = plain(&files);
    let d = pipeline("own_g_wp271_sf1_using_decl", &as_refs(&p), "rebuilt: gen\n", &["a.cpp"]);
    assert!(d.fold_error.is_none(), "{}", d.why());
    assert_eq!(
        d.accepted,
        Some(true),
        "at head the plan is accepted (class X post); under MR2 it is not accepted:\n{}",
        d.why()
    );
    assert!(!d.post_ok, "class X post fails closed at clang until K2:\n{}", d.why());
}

/// Every keyed unit recorded in `MembersFact` for an owned opening in `rel` (`members`
/// and `unnamed`, with TU-local unnamed units scoped by the opening's file).
fn owned_opening_fact_units(fx: &Fixture, rel: &str) -> (BTreeSet<Digest>, BTreeSet<Digest>) {
    let want = fx.tree.root().join(rel);
    let want_bytes = want.to_str().unwrap().as_bytes();
    let mut members = BTreeSet::new();
    let mut unnamed = BTreeSet::new();
    for obs in &fx.extracted {
        for (blob, _) in obs.blobs.values() {
            if blob.file != want_bytes {
                continue;
            }
            if let Some(pl) = blob.row(FACT_KIND_MEMBERS) {
                let fact = MembersFact::from_bytes(pl).unwrap();
                for op in fact.openings {
                    for m in op.members {
                        members.insert(m.key);
                    }
                    for u in op.unnamed {
                        let id = if u.tu_local() {
                            slip_model::migrate::local_unit_key(&u.key, &blob.file)
                        } else {
                            u.key
                        };
                        unnamed.insert(id);
                    }
                }
            }
        }
    }
    (members, unnamed)
}

/// Placements of a body inside an owned root opening `a.h` (and, for `include`, `body.inc`):
/// directly, via `#include` inside the opening, and via a macro expanded inside the opening.
fn owned_placement(place: &str, open: &str, body: &str) -> (String, Option<String>) {
    let pre = "#pragma once\nnamespace other { inline int o() { return 3; } }\n";
    match place {
        "direct" => {
            (format!("{pre}{open}\n{body}\ninline int anchor() {{ return 1; }}\n}}\n"), None)
        }
        "include" => (
            format!(
                "{pre}{open}\n#include \"body.inc\"\ninline int anchor() {{ return 1; }}\n}}\n"
            ),
            Some(format!("{body}\n")),
        ),
        "macro" => (
            format!(
                "{pre}#define UNITS {body}\n{open}\nUNITS\ninline int anchor() {{ return 1; }}\n}}\n"
            ),
            None,
        ),
        _ => unreachable!("{place}"),
    }
}

/// WP-271 N-4 (design 254r2 R4; T-B2's twin on the owned-opening path):
/// `collect_block_movers` iterates `members::collect_subtree_units` (`member_units`, the
/// single enumerator). Probes **using-directives**, **using-shadows**, and **anonymous
/// unions** in an owned opening, written **directly**, **via `#include`**, and **via a
/// macro**:
/// - Every construct/placement that extracts cleanly is verified both moving (all-movers)
///   and staying (pinned via `anchor` / `stay`), with exact `kept`/`local_kept` and full
///   `consulted` parity between `plan_unit` (`collect_block_movers`) and `MembersFact`
///   (`members` ∪ `unnamed`).
/// - On `inline namespace legacy` (`inline_mismatch` refusal against non-inline `acme`),
///   `using_shadow` pins BOTH the using-declaration and its using-shadow (matching
///   `members::collect`), while `unnamed` units (`using_directive`, anonymous union
///   unnamed object) are consulted without leaking unpinnable keys into refusal pins.
/// - `anon_union/include` (a TU-local `static union` inside an `#include`d fragment in an
///   owned opening) fails closed with `unit_unknown: unnamed_scope` (design 232r §3.1);
///   `anon_union/include_opening` (an `#include`d owned header opening `namespace legacy`
///   itself) moves, stays, and matches `MembersFact` cleanly.
#[test]
#[allow(clippy::too_many_lines, reason = "9-variant owned-opening unit-kind matrix probe")]
fn own_g_owned_opening_unit_kinds_direct_include_macro() {
    let kinds: [(&str, &str); 3] = [
        ("using_directive", "using namespace ::other;"),
        ("using_shadow", "using ::other::o;"),
        ("anon_union", "static union { int kau; };"),
    ];
    let use_cpp = "#include \"a.h\"\nint main() { return $(legacy::anchor|legacy::anchor)(); }\n";

    for (kind, body) in kinds {
        for place in ["direct", "include", "macro"] {
            let tag = format!("own_g_wp271_n4_{kind}_{place}");
            let (a_h, inc) = owned_placement(place, "namespace legacy {", body);
            let mut files = vec![("a.h", a_h.as_str()), ("a.cpp", use_cpp)];
            if let Some(inc) = &inc {
                files.push(("body.inc", inc.as_str()));
            }
            if kind == "anon_union" && place == "include" {
                // Design 232r §3.1: a TU-local anonymous union inside `#include "body.inc"`
                // in an owned opening has its unnamed object scoped by `body.inc`, not
                // `a.h`, so the extract fails closed with `unnamed_scope`.
                let e = fold_error(&tag, &files, &one("a.cpp"), "");
                assert!(
                    e.contains("unit_unknown: unnamed_scope"),
                    "{tag}: expected unnamed_scope, got: {e}"
                );
                continue;
            }

            // 1. All-movers: moves cleanly, clang + verify accept, and `plan_unit`
            //    (`collect_block_movers`) consults `basis.is_stay` for EVERY unit in
            //    `MembersFact` (`members` and `unnamed` alike).
            let r_move = run(&format!("{tag}_move"), &files, &one("a.cpp"), "");
            assert_no_refusal(&r_move);
            assert!(!r_move.stays("legacy::anchor()"), "{tag}: {}", r_move.summary());
            let (fact_members, fact_unnamed) = owned_opening_fact_units(&r_move.fx, "a.h");
            match kind {
                "using_directive" => {
                    assert!(
                        !fact_unnamed.is_empty(),
                        "{tag}: using-directive must be in MembersFact.unnamed"
                    );
                }
                "using_shadow" => {
                    // `anchor`, the `using ::other::o;` declaration, and its using-shadow.
                    assert!(
                        fact_members.len() >= 3,
                        "{tag}: expected anchor + using-decl + using-shadow, got {}",
                        fact_members.len()
                    );
                }
                "anon_union" => {
                    // `anchor` + anonymous union record in `members`; unnamed object in `unnamed`.
                    assert!(
                        fact_members.len() >= 2,
                        "{tag}: expected anchor + anon union record, got {}",
                        fact_members.len()
                    );
                    assert!(
                        !fact_unnamed.is_empty(),
                        "{tag}: anon union unnamed object must be in MembersFact.unnamed"
                    );
                }
                _ => unreachable!("{kind}"),
            }
            let plan_move =
                plan_full(&r_move.fx, "a.cpp", &[], &r_move.out).expect("plan_unit (move)");
            for k in fact_members.iter().chain(fact_unnamed.iter()) {
                assert!(
                    plan_move.consulted.keys.contains(&slip_model::migrate::consult_stay_key(k)),
                    "{tag} (move): collect_block_movers must consult stay key {k}"
                );
            }

            // 2. All-stayers (every unit in the opening stays): stays cleanly, clang +
            //    verify accept, kept/local_kept contains the unit, and `plan_unit` consults
            //    every unit (`members` ∪ `unnamed`).
            let stay_pol = match kind {
                "using_directive" => "stay legacy::anchor\n",
                "using_shadow" => "stay legacy::anchor\nstay legacy::o\n",
                "anon_union" => "stay legacy::anchor\nstay legacy::kau\n",
                _ => unreachable!("{kind}"),
            };
            let r_stay = run(&format!("{tag}_stay"), &files, &one("a.cpp"), stay_pol);
            assert_no_refusal(&r_stay);
            assert!(r_stay.stays("legacy::anchor()"), "{tag}: {}", r_stay.summary());
            let (stay_members, stay_unnamed) = owned_opening_fact_units(&r_stay.fx, "a.h");
            let stayed_kept: BTreeSet<Digest> = r_stay
                .out
                .stay_set
                .kept
                .iter()
                .copied()
                .chain(
                    r_stay
                        .out
                        .stay_set
                        .local_kept
                        .iter()
                        .map(|l| slip_model::migrate::local_unit_key(&l.key, &l.file)),
                )
                .collect();
            for k in stay_members.iter().chain(stay_unnamed.iter()) {
                assert!(
                    stayed_kept.contains(k),
                    "{tag} (stay): unit {k} must be exported to kept/local_kept"
                );
            }
            let plan_stay =
                plan_full(&r_stay.fx, "a.cpp", &[], &r_stay.out).expect("plan_unit (stay)");
            for k in stay_members.iter().chain(stay_unnamed.iter()) {
                assert!(
                    plan_stay.consulted.keys.contains(&slip_model::migrate::consult_stay_key(k)),
                    "{tag} (stay): collect_block_movers must consult stay key {k}"
                );
            }

            // 3. `inline_mismatch` refusal on `inline namespace legacy` (with non-inline
            //    `namespace acme {}`): pins come directly from `collect_block_movers`.
            //    Every pinnable member mover (`fact_members`) is pinned — including
            //    using-shadows! — while unpinnable `unnamed` units are consulted without
            //    leaking into refusal pins.
            let (inl_h, inl_inc) = owned_placement(place, "inline namespace legacy {", body);
            let inl_cpp =
                "namespace acme {}\n#include \"a.h\"\nint main() { return legacy::anchor(); }\n";
            let mut inl_files = vec![("a.h", inl_h.as_str()), ("a.cpp", inl_cpp)];
            if let Some(inc) = &inl_inc {
                inl_files.push(("body.inc", inc.as_str()));
            }
            let r_inl = converge(&format!("{tag}_inline"), &inl_files, &one("a.cpp"), "");
            let (inl_members, inl_unnamed) = owned_opening_fact_units(&r_inl.fx, "a.h");
            let plan_inl =
                plan_full(&r_inl.fx, "a.cpp", &[], &r_inl.out).expect("plan_unit (inline)");
            let pinned: BTreeSet<Digest> = plan_inl
                .pins
                .as_deref()
                .unwrap_or(&[])
                .iter()
                .flat_map(|p| p.pins.iter().copied())
                .collect();
            assert_eq!(
                pinned, inl_members,
                "{tag} (inline_mismatch): collect_block_movers pins must equal MembersFact.members"
            );
            for k in &inl_unnamed {
                assert!(
                    !pinned.contains(k),
                    "{tag} (inline_mismatch): unnamed unit {k} must not leak into refusal pins"
                );
                assert!(
                    plan_inl.consulted.keys.contains(&slip_model::migrate::consult_stay_key(k)),
                    "{tag} (inline_mismatch): unnamed unit {k} must still be consulted"
                );
            }
        }
    }

    // Companion `#include` probe for `anon_union`: an `#include`d owned header that opens
    // `namespace legacy` itself (`inc/u.h`). Its TU-local unnamed object is scoped by its
    // own opening's file (`inc/u.h`), so it extracts, moves, stays, and matches cleanly.
    let inc_u = "#pragma once\nnamespace legacy {\nstatic union { int kau; };\ninline int anchor() { return 1; }\n}\n";
    let a_cpp = "#include \"inc/u.h\"\nint main() { return $(legacy::anchor|legacy::anchor)(); }\n";
    let files = [("inc/u.h", inc_u), ("a.cpp", a_cpp)];
    let r_move = run("own_g_wp271_n4_anon_union_inc_open_move", &files, &one("a.cpp"), "");
    assert_no_refusal(&r_move);
    let (m_move, u_move) = owned_opening_fact_units(&r_move.fx, "inc/u.h");
    assert!(m_move.len() >= 2 && !u_move.is_empty());
    let plan_move = plan_full(&r_move.fx, "a.cpp", &[], &r_move.out).expect("plan_unit");
    for k in m_move.iter().chain(u_move.iter()) {
        assert!(plan_move.consulted.keys.contains(&slip_model::migrate::consult_stay_key(k)));
    }
    let r_stay = run(
        "own_g_wp271_n4_anon_union_inc_open_stay",
        &files,
        &one("a.cpp"),
        "stay legacy::anchor\nstay legacy::kau\n",
    );
    assert_no_refusal(&r_stay);
    assert!(r_stay.stays("legacy::anchor()"));
}

/// WP-271 R7 (design 254r2 §4, Kiln WP-4183): a `-D` command-line macro spells its tokens
/// in no source file (`PpRecord::spelled_in` returns `SpelledIn::Outside`), so it is never
/// classified as `S1g`:
/// - For a root opening (`namespace CMD_NS { ... }`), `N = Uneditable` × `W = Owned` ->
///   `Owned(Uneditable)` (`macro_body` block refusal, never `S1g`).
/// - For a B-qual declarator (`int CMD_NS::q() { return 1; }`), never `S1g` (fails closed
///   at clang/verify until K2).
#[test]
fn own_g_spelled_in_cmdline_macro_is_outside() {
    // 1. Opening named by `-DCMD_NS=legacy` in an owned file -> `macro_body`, never `S1g`.
    let files = [(
        "a.cpp",
        "namespace CMD_NS { inline int h() { return 1; } }\n\
         int main() { return $(legacy::h|legacy::h)(); }\n",
    )];
    let obs: &[(&str, &[&str])] = &[("a.cpp", &["-DCMD_NS=legacy"])];
    let r = run("own_g_wp271_r7_cmdline_open", &files, obs, "");
    assert!(
        r.refused(0, "a.cpp", BlockRefusalKind::MacroBody),
        "cmdline macro opening must refuse macro_body:\n{}",
        r.summary()
    );
    assert!(!r.reasons("legacy::h()").contains(&StayReason::S1gGenerated), "{}", r.summary());
    assert_eq!(count(&r.out, "m4.fold.generated_held"), 0, "{}", r.summary());

    // 2. B-qual declarator qualified by `-DCMD_NS=legacy` -> not `S1g`, never accepted broken.
    let a = format!("#include \"api.h\"\nint CMD_NS::q() {{ return 1; }}\n{Q_TAIL}");
    let files = [("api.h", API), ("a.cpp", a.as_str())];
    let r = converge("own_g_wp271_r7_cmdline_bqual", &files, obs, "");
    assert!(!r.reasons("legacy::q()").contains(&StayReason::S1gGenerated), "{}", r.summary());
    assert_eq!(count(&r.out, "m4.fold.generated_held"), 0, "{}", r.summary());
    let p = plain(&files);
    let d = pipeline_with(
        "own_g_wp271_r7_cmdline_bqual",
        &as_refs(&p),
        "rebuilt: gen\n",
        &["a.cpp"],
        &["-DCMD_NS=legacy"],
        None,
    );
    assert!(d.closed(), "{}", d.why());
}
