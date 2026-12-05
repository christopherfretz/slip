//! Re-check 4 of WP-249 (zz, local only): variants of the link oracle's three named
//! blind shapes. A wrong image the oracle ends `Linked` is a named limit; one verify
//! ACCEPTS too is a wrong answer (WA).

use super::*;

/// (tag, pre, post overrides, mains, policy, wrong)
type P<'a> =
    (&'a str, &'a [(&'a str, &'a str)], &'a [(&'a str, &'a str)], &'a [&'a str], &'a str, bool);

fn judge4(root: &Path, cases: &[P<'_>]) -> Vec<String> {
    let mut out = Vec::new();
    for &(tag, pre, post, mains, policy, wrong) in cases {
        let (got, a, b) = link_pair_policy(root, &(tag, pre, post, mains), policy);
        let verdict = if verify_target() {
            let (pd, qd) = (root.join(format!("{tag}_pre")), root.join(format!("{tag}_post")));
            let obs: Vec<(&str, &[&str])> = mains.iter().map(|m| (*m, &[][..])).collect();
            let stays = policy_stays(policy);
            let img = verify_cli::Image {
                pre: &pd,
                post: &qd,
                observers: &obs,
                declared: "relocate legacy => :: acme\n",
                kept_keys: &[],
                stays: &stays,
                std: "c++20",
            };
            match verify_cli::try_verify(
                &verify_cli::slip_bin(),
                &root.join(format!("{tag}_vf")),
                &img,
            ) {
                Ok(verify_cli::Outcome::Verified) => "verified".to_owned(),
                Ok(verify_cli::Outcome::Rejected(r)) => format!("rejected {:?}", r.lines),
                Ok(o) => format!("{o:?}").chars().take(400).collect(),
                Err(e) => format!("failed {e}").chars().take(400).collect(),
            }
        } else {
            "not run".to_owned()
        };
        let hole = wrong && got == Link::Linked;
        let wa = wrong && verdict == "verified";
        let fp = !wrong && verdict != "verified" && verify_target();
        let line = format!(
            "{tag}: {}{}{}wrong={wrong} link={got:?} exit pre={a:?} post={b:?} verify={verdict}",
            if hole { "ORACLE-BLIND " } else { "" },
            if wa { "WA!! " } else { "" },
            if fp { "OK-NOT-VERIFIED " } else { "" },
        );
        eprintln!("ZZR4 {line}");
        out.push(line);
    }
    out
}

#[test]
fn zz_review_249r4_blind_variants() {
    let root = test_root("zz249r4_blind");
    // V1: an owned inline function in a header; after the move one TU sees a
    // dependency's better `acme::k`, the other finds `legacy::k` by ADL only: the two
    // COMDATs of `acme::f` disagree (the linker keeps one). a.cpp already references
    // both `k`s, so its symbol table is the same.
    let v1_old = "#pragma once\nnamespace legacy { struct Tag {}; inline int k(Tag, long) { return 1; } }\n";
    let v1_new = "#pragma once\n#include \"old.h\"\nnamespace acme { inline int k(legacy::Tag, int) { return 2; } }\n";
    let v1_h_pre = "#pragma once\n#include \"old.h\"\nnamespace legacy { inline int f(Tag t) { return k(t, 0); } }\n";
    let v1_h_bad = "#pragma once\n#include \"old.h\"\nnamespace acme { inline int f(legacy::Tag t) { return k(t, 0); } }\n";
    let v1_h_ok = "#pragma once\n#include \"old.h\"\nnamespace acme { inline int f(legacy::Tag t) { return legacy::k(t, 0); } }\n";
    let v1_a = |ns: &str| format!("#include \"new.h\"\n#include \"h.h\"\nint a() {{ return {ns}::f({{}}); }}\nint other() {{ return acme::k({{}}, 0) + legacy::k({{}}, 0L); }}\n");
    let v1_m = |ns: &str| format!("#include \"h.h\"\nint a();\nint main() {{ return a() + {ns}::f({{}}) - 2; }}\n");
    let (v1_a_pre, v1_a_post, v1_m_pre, v1_m_post) =
        (v1_a("legacy"), v1_a("acme"), v1_m("legacy"), v1_m("acme"));
    let v1: &[(&str, &str)] = &[
        ("dep/old.h", v1_old),
        ("dep/new.h", v1_new),
        ("h.h", v1_h_pre),
        ("a.cpp", &v1_a_pre),
        ("m.cpp", &v1_m_pre),
    ];
    let v1_bad: &[(&str, &str)] = &[("h.h", v1_h_bad), ("a.cpp", &v1_a_post), ("m.cpp", &v1_m_post)];
    let v1_ok: &[(&str, &str)] = &[("h.h", v1_h_ok), ("a.cpp", &v1_a_post), ("m.cpp", &v1_m_post)];
    // V2: a block-scope using-declaration whose nested-name `Y` now finds the
    // dependency's `acme::Y`.
    let y_old = "#pragma once\nnamespace legacy { namespace Y { inline int g() { return 1; } } }\n";
    let y_new = "#pragma once\nnamespace acme { namespace Y { inline int g() { return 2; } } }\n";
    let inc = "#include \"old.h\"\n#include \"new.h\"\n";
    let v2 = |ns: &str, q: &str| format!("{inc}namespace {ns} {{ int use() {{ using {q}Y::g; return g(); }} }}\nint main() {{ return {ns}::use() - 1; }}\n");
    let (v2_pre, v2_ok, v2_bad) = (v2("legacy", ""), v2("acme", "legacy::"), v2("acme", ""));
    let v2f: &[(&str, &str)] = &[("dep/old.h", y_old), ("dep/new.h", y_new), ("m.cpp", &v2_pre)];
    // V2b: the same at namespace scope.
    let v2b = |ns: &str, q: &str| format!("{inc}namespace {ns} {{ using {q}Y::g; int use() {{ return g(); }} }}\nint main() {{ return {ns}::use() - 1; }}\n");
    let (v2b_pre, v2b_ok, v2b_bad) = (v2b("legacy", ""), v2b("acme", "legacy::"), v2b("acme", ""));
    let v2bf: &[(&str, &str)] = &[("dep/old.h", y_old), ("dep/new.h", y_new), ("m.cpp", &v2b_pre)];
    // V3: a default argument `d()` now finds the dependency's `acme::d`.
    let d_old = "#pragma once\nnamespace legacy { inline int d() { return 1; } }\n";
    let d_new = "#pragma once\nnamespace acme { inline int d() { return 2; } }\n";
    let v3 = |ns: &str, q: &str| format!("{inc}namespace {ns} {{ int use(int x = {q}d()) {{ return x; }} }}\nint main() {{ return {ns}::use() - 1; }}\n");
    let (v3_pre, v3_ok, v3_bad) = (v3("legacy", ""), v3("acme", "legacy::"), v3("acme", ""));
    let v3f: &[(&str, &str)] = &[("dep/old.h", d_old), ("dep/new.h", d_new), ("m.cpp", &v3_pre)];
    // V3t: a default template argument names a type that is now the dependency's.
    let t_old = "#pragma once\nnamespace legacy { struct DepT { int v = 1; }; }\n";
    let t_new = "#pragma once\nnamespace acme { struct DepT { int v = 2; }; }\n";
    let v3t = |ns: &str, q: &str| format!("{inc}namespace {ns} {{ template <class T = {q}DepT> int use() {{ return T{{}}.v; }} }}\nint main() {{ return {ns}::use() - 1; }}\n");
    let (v3t_pre, v3t_ok, v3t_bad) = (v3t("legacy", ""), v3t("acme", "legacy::"), v3t("acme", ""));
    let v3tf: &[(&str, &str)] = &[("dep/old.h", t_old), ("dep/new.h", t_new), ("m.cpp", &v3t_pre)];
    // V4: a type rebound inside a class member's signature (parameter and return).
    let v4 = |ns: &str, q: &str| format!("{inc}namespace {ns} {{ struct S {{ int m({q}DepT t); {q}DepT get(); }}; int S::m({q}DepT t) {{ return t.v; }} {q}DepT S::get() {{ return {{}}; }} }}\nint main() {{ {ns}::S s; return s.m({{}}) + s.get().v - 2; }}\n");
    let (v4_pre, v4_ok, v4_bad) = (v4("legacy", ""), v4("acme", "legacy::"), v4("acme", ""));
    let v4f: &[(&str, &str)] = &[("dep/old.h", t_old), ("dep/new.h", t_new), ("m.cpp", &v4_pre)];
    // V4b: a data member's type only (no symbol names it).
    let v4b = |ns: &str, q: &str| format!("{inc}namespace {ns} {{ struct S {{ {q}DepT t; }}; int read(S s) {{ return s.t.v; }} }}\nint main() {{ return {ns}::read({{}}) - 1; }}\n");
    let (v4b_pre, v4b_ok, v4b_bad) = (v4b("legacy", ""), v4b("acme", "legacy::"), v4b("acme", ""));
    let v4bf: &[(&str, &str)] = &[("dep/old.h", t_old), ("dep/new.h", t_new), ("m.cpp", &v4b_pre)];
    // V5: a dependent call in a template: ordinary lookup at the definition finds
    // the dependency's `acme::h(int)` after the move.
    let h_old = "#pragma once\nnamespace legacy { inline int h(long) { return 1; } }\n";
    let h_new = "#pragma once\nnamespace acme { inline int h(int) { return 2; } }\n";
    let v5 = |ns: &str, q: &str| format!("{inc}namespace {ns} {{ template <class T> int use(T t) {{ return {q}h(t); }} }}\nint main() {{ return {ns}::use(0) - 1; }}\n");
    let (v5_pre, v5_ok, v5_bad) = (v5("legacy", ""), v5("acme", "legacy::"), v5("acme", ""));
    let v5f: &[(&str, &str)] = &[("dep/old.h", h_old), ("dep/new.h", h_new), ("m.cpp", &v5_pre)];
    // V6: an unevaluated operand (`sizeof`) names a type now the dependency's.
    let s_old = "#pragma once\nnamespace legacy { struct DepT { int v; }; }\n";
    let s_new = "#pragma once\nnamespace acme { struct DepT { int v; int w; }; }\n";
    let v6 = |ns: &str, q: &str| format!("{inc}namespace {ns} {{ int use() {{ return sizeof({q}DepT); }} }}\nint main() {{ return {ns}::use() - 4; }}\n");
    let (v6_pre, v6_ok, v6_bad) = (v6("legacy", ""), v6("acme", "legacy::"), v6("acme", ""));
    let v6f: &[(&str, &str)] = &[("dep/old.h", s_old), ("dep/new.h", s_new), ("m.cpp", &v6_pre)];
    // V7: the call is in an owned macro's expansion, the macro unchanged.
    let v7 = |ns: &str, body: &str| format!("{inc}#define CALL d()\nnamespace {ns} {{ int use() {{ return {body}; }} }}\nint main() {{ return {ns}::use() - 1; }}\n");
    let (v7_pre, v7_ok, v7_bad) = (v7("legacy", "CALL"), v7("acme", "legacy::d()"), v7("acme", "CALL"));
    let v7f: &[(&str, &str)] = &[("dep/old.h", d_old), ("dep/new.h", d_new), ("m.cpp", &v7_pre)];
    let (am, m): (&[&str], &[&str]) = (&["m.cpp", "a.cpp"], &["m.cpp"]);
    let cases: &[P<'_>] = &[
        ("v1_comdat_bad", v1, v1_bad, am, "", true),
        ("v1_comdat_ok", v1, v1_ok, am, "", false),
        ("v2_usingdecl_bad", v2f, &[("m.cpp", &v2_bad)], m, "", true),
        ("v2_usingdecl_ok", v2f, &[("m.cpp", &v2_ok)], m, "", false),
        ("v2b_ns_usingdecl_bad", v2bf, &[("m.cpp", &v2b_bad)], m, "", true),
        ("v2b_ns_usingdecl_ok", v2bf, &[("m.cpp", &v2b_ok)], m, "", false),
        ("v3_defarg_bad", v3f, &[("m.cpp", &v3_bad)], m, "", true),
        ("v3_defarg_ok", v3f, &[("m.cpp", &v3_ok)], m, "", false),
        ("v3t_deftarg_bad", v3tf, &[("m.cpp", &v3t_bad)], m, "", true),
        ("v3t_deftarg_ok", v3tf, &[("m.cpp", &v3t_ok)], m, "", false),
        ("v4_member_sig_bad", v4f, &[("m.cpp", &v4_bad)], m, "", true),
        ("v4_member_sig_ok", v4f, &[("m.cpp", &v4_ok)], m, "", false),
        ("v4b_member_type_bad", v4bf, &[("m.cpp", &v4b_bad)], m, "", true),
        ("v4b_member_type_ok", v4bf, &[("m.cpp", &v4b_ok)], m, "", false),
        ("v5_dependent_bad", v5f, &[("m.cpp", &v5_bad)], m, "", true),
        ("v5_dependent_ok", v5f, &[("m.cpp", &v5_ok)], m, "", false),
        ("v6_sizeof_bad", v6f, &[("m.cpp", &v6_bad)], m, "", true),
        ("v6_sizeof_ok", v6f, &[("m.cpp", &v6_ok)], m, "", false),
        ("v7_macro_bad", v7f, &[("m.cpp", &v7_bad)], m, "", true),
        ("v7_macro_ok", v7f, &[("m.cpp", &v7_ok)], m, "", false),
    ];
    let lines = judge4(&root, cases);
    let was: Vec<&String> = lines.iter().filter(|l| l.contains("WA!!")).collect();
    assert!(was.is_empty(), "WA:\n{}", lines.join("\n"));
    eprintln!("ZZR4 all:\n{}", lines.join("\n"));
}

/// Own mutant `r4_fold_noninjective` survives the suite: no test needs the matching
/// to be one for one. Two declared-only overloads (a `moves` target names them)
/// folded into one post name: the injective matching rejects it.
#[test]
fn zz_review_249r4_fold_two_declared_into_one() {
    let root = test_root("zz249r4_fold");
    let t = "#pragma once\nnamespace legacy { struct T {}; }\nnamespace acme { struct T {}; }\n";
    let pre = "#include \"t.h\"\nnamespace legacy { int g(T); int g(acme::T); }\nint use() { return legacy::g(legacy::T{}) + legacy::g(acme::T{}); }\n";
    let bad = "#include \"t.h\"\nnamespace acme { int g(acme::T); }\nint use() { return acme::g(acme::T{}) + acme::g(acme::T{}); }\n";
    let ok = "#include \"t.h\"\nnamespace acme { int g(legacy::T); int g(acme::T); }\nint use() { return acme::g(legacy::T{}) + acme::g(acme::T{}); }\n";
    let files: &[(&str, &str)] = &[("dep/t.h", t), ("m.cpp", pre)];
    let policy = OraclePolicy { stays: Vec::new(), moves: vec!["legacy::g".to_owned()] };
    let (got_bad, ..) = link_pair_with(&root, &("fold_bad", files, &[("m.cpp", bad)], &["m.cpp"]), &policy);
    let (got_ok, ..) = link_pair_with(&root, &("fold_ok", files, &[("m.cpp", ok)], &["m.cpp"]), &policy);
    eprintln!("ZZR4 fold bad={got_bad:?} ok={got_ok:?}");
    assert!(matches!(got_bad, Link::Rejected(_)), "a fold of two names maps: {got_bad:?}");
    assert_eq!(got_ok, Link::Linked);
}
