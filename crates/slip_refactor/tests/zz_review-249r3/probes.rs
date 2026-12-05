//! Re-check 3 of WP-249 (zz, local only): the per-object link oracle (FR3) on
//! rebinding variants the brief names, and the engine on the same shapes. A wrong
//! image the oracle ends `Linked` is an oracle hole; one verify accepts too is a WA.

use super::*;

/// (tag, pre, m.cpp's post, mains, policy, wrong)
type P<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a str, &'a [&'a str], &'a str, bool);

fn judge(root: &Path, cases: &[P<'_>]) -> Vec<String> {
    let mut out = Vec::new();
    for &(tag, pre, post, mains, policy, wrong) in cases {
        let (got, a, b) = link_pair_policy(root, &(tag, pre, &[("m.cpp", post)], mains), policy);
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
            match verify_cli::try_verify(&verify_cli::slip_bin(), &root.join(format!("{tag}_vf")), &img) {
                Ok(verify_cli::Outcome::Verified) => "verified".to_owned(),
                Ok(o) => format!("{o:?}").chars().take(200).collect(),
                Err(e) => format!("failed {e}").chars().take(200).collect(),
            }
        } else {
            "not run".to_owned()
        };
        let hole = wrong && got == Link::Linked;
        let wa = wrong && verdict == "verified";
        let line = format!(
            "{tag}: {}{}wrong={wrong} link={got:?} exit pre={a:?} post={b:?} verify={verdict}",
            if hole { "ORACLE-HOLE " } else { "" },
            if wa { "WA!! " } else { "" },
        );
        eprintln!("ZZR3 {line}");
        out.push(line);
    }
    out
}

const N_H: &str = "#pragma once\nnamespace acme { int d(); }\n";
const N_CPP: &str = "#include \"n.h\"\nnamespace acme { int d() { return 2; } }\n";

#[test]
fn zz_review_249r3_link_oracle_rebind_variants() {
    let root = test_root("zz249r3_rebind");
    // p1: l1 where the object already references acme::d elsewhere: the per-object
    // symbol table is the same before and after the rebinding.
    let p1_pre = "#include \"n.h\"\nnamespace legacy { int d() { return 1; } int use() { return d(); } }\nint other() { return acme::d(); }\nint main() { return legacy::use() - 1; }\n";
    let p1_ok = "#include \"n.h\"\nnamespace legacy { int d() { return 1; } }\nnamespace acme { int use() { return legacy::d(); } }\nint other() { return acme::d(); }\nint main() { return acme::use() - 1; }\n";
    let p1_bad = "#include \"n.h\"\nnamespace legacy { int d() { return 1; } }\nnamespace acme { int use() { return d(); } }\nint other() { return acme::d(); }\nint main() { return acme::use() - 1; }\n";
    let p1: &[(&str, &str)] = &[("dep/n.h", N_H), ("n.cpp", N_CPP), ("m.cpp", p1_pre)];
    // p1n: the same without main (nothing but verify and the oracle judges).
    let p1n_pre = "#include \"n.h\"\nnamespace legacy { int d() { return 1; } int use() { return d(); } }\nint other() { return acme::d(); }\n";
    let p1n_ok = "#include \"n.h\"\nnamespace legacy { int d() { return 1; } }\nnamespace acme { int use() { return legacy::d(); } }\nint other() { return acme::d(); }\n";
    let p1n_bad = "#include \"n.h\"\nnamespace legacy { int d() { return 1; } }\nnamespace acme { int use() { return d(); } }\nint other() { return acme::d(); }\n";
    let p1n: &[(&str, &str)] = &[("dep/n.h", N_H), ("n.cpp", N_CPP), ("m.cpp", p1n_pre)];
    // p2: a dependency's inline (COMDAT, W) definitions in both roots; the moved use()
    // calls an unqualified h(), now the dependency's acme::h. The pre definition is in
    // the image's object (emitted there), so it is mapped.
    let old_h = "#pragma once\nnamespace legacy { inline int h() { return 1; } }\n";
    let new_h = "#pragma once\nnamespace acme { inline int h() { return 2; } }\n";
    let p2_pre = "#include \"old.h\"\n#include \"new.h\"\nnamespace legacy { int use() { return h(); } }\nint main() { return legacy::use() - 1; }\n";
    let p2_ok = "#include \"old.h\"\n#include \"new.h\"\nnamespace acme { int use() { return legacy::h(); } }\nint main() { return acme::use() - 1; }\n";
    let p2_bad = "#include \"old.h\"\n#include \"new.h\"\nnamespace acme { int use() { return h(); } }\nint main() { return acme::use() - 1; }\n";
    let p2: &[(&str, &str)] = &[("dep/old.h", old_h), ("dep/new.h", new_h), ("m.cpp", p2_pre)];
    let p2n_pre = "#include \"old.h\"\n#include \"new.h\"\nnamespace legacy { int use() { return h(); } }\n";
    let p2n_bad = "#include \"old.h\"\n#include \"new.h\"\nnamespace acme { int use() { return h(); } }\n";
    let p2n: &[(&str, &str)] = &[("dep/old.h", old_h), ("dep/new.h", new_h), ("m.cpp", p2n_pre)];
    // p2t: the same with function templates (instantiated in two objects).
    let old_t = "#pragma once\nnamespace legacy { template <class T> int t(T) { return 1; } }\n";
    let new_t = "#pragma once\nnamespace acme { template <class T> int t(T) { return 2; } }\n";
    let p2t_pre = "#include \"old.h\"\n#include \"new.h\"\nnamespace legacy { int use() { return t(1); } }\nint other();\nint main() { return legacy::use() + other() - 2; }\n";
    let p2t_bad = "#include \"old.h\"\n#include \"new.h\"\nnamespace acme { int use() { return t(1); } }\nint other();\nint main() { return acme::use() + other() - 2; }\n";
    let p2t_o = "#include \"old.h\"\nint other() { return legacy::t(5); }\n";
    let p2t: &[(&str, &str)] =
        &[("dep/old.h", old_t), ("dep/new.h", new_t), ("o.cpp", p2t_o), ("m.cpp", p2t_pre)];
    // p4: a type rebinding: the moved function's parameter `DepT` now names the
    // dependency's acme::DepT. Types have no symbol; the oracle respells any
    // `legacy::` inside a defined name.
    let old_ty = "#pragma once\nnamespace legacy { struct DepT { int v = 1; }; }\n";
    let new_ty = "#pragma once\nnamespace acme { struct DepT { int v = 2; }; }\n";
    let p4_pre = "#include \"old.h\"\n#include \"new.h\"\nnamespace legacy { int use(DepT t) { return t.v; } }\n";
    let p4_ok = "#include \"old.h\"\n#include \"new.h\"\nnamespace acme { int use(legacy::DepT t) { return t.v; } }\n";
    let p4_bad = "#include \"old.h\"\n#include \"new.h\"\nnamespace acme { int use(DepT t) { return t.v; } }\n";
    let p4: &[(&str, &str)] = &[("dep/old.h", old_ty), ("dep/new.h", new_ty), ("m.cpp", p4_pre)];
    let p4m_pre = "#include \"old.h\"\n#include \"new.h\"\nnamespace legacy { int use(DepT t) { return t.v; } }\nint main() { return legacy::use({}) - 1; }\n";
    let p4m_bad = "#include \"old.h\"\n#include \"new.h\"\nnamespace acme { int use(DepT t) { return t.v; } }\nint main() { return acme::use({}) - 1; }\n";
    let p4m: &[(&str, &str)] =
        &[("dep/old.h", old_ty), ("dep/new.h", new_ty), ("m.cpp", p4m_pre)];
    // p6: extern "C": the moved use() calls cf(1), which found legacy's C cf(int),
    // now the dependency's acme::cf(long); the object also calls both elsewhere.
    let c_old = "#pragma once\nnamespace legacy { extern \"C\" int cf(int); }\n";
    let c_new = "#pragma once\nnamespace acme { int cf(long); }\n";
    let c_cpp = "#include \"old.h\"\n#include \"new.h\"\nextern \"C\" int cf(int) { return 1; }\nnamespace acme { int cf(long) { return 2; } }\n";
    let p6_pre = "#include \"old.h\"\n#include \"new.h\"\nnamespace legacy { int use() { return cf(1); } }\nint other() { return legacy::cf(1) + acme::cf(1L); }\n";
    let p6_ok = "#include \"old.h\"\n#include \"new.h\"\nnamespace acme { int use() { return legacy::cf(1); } }\nint other() { return legacy::cf(1) + acme::cf(1L); }\n";
    let p6_bad = "#include \"old.h\"\n#include \"new.h\"\nnamespace acme { int use() { return cf(1); } }\nint other() { return legacy::cf(1) + acme::cf(1L); }\n";
    let p6: &[(&str, &str)] =
        &[("dep/old.h", c_old), ("dep/new.h", c_new), ("c.cpp", c_cpp), ("m.cpp", p6_pre)];
    let mn: &[&str] = &["m.cpp", "n.cpp"];
    let m: &[&str] = &["m.cpp"];
    let mo: &[&str] = &["m.cpp", "o.cpp"];
    let mc: &[&str] = &["m.cpp", "c.cpp"];
    let cases: &[P<'_>] = &[
        ("p1_overlap_bad", p1, p1_bad, mn, "stay legacy::d\n", true),
        ("p1_overlap_ok", p1, p1_ok, mn, "stay legacy::d\n", false),
        ("p1n_overlap_bad", p1n, p1n_bad, mn, "stay legacy::d\n", true),
        ("p1n_overlap_ok", p1n, p1n_ok, mn, "stay legacy::d\n", false),
        ("p2_inline_dep_bad", p2, p2_bad, m, "", true),
        ("p2_inline_dep_ok", p2, p2_ok, m, "", false),
        ("p2n_inline_dep_bad", p2n, p2n_bad, m, "", true),
        ("p2t_template_dep_bad", p2t, p2t_bad, mo, "", true),
        ("p4_type_rebind_bad", p4, p4_bad, m, "", true),
        ("p4_type_rebind_ok", p4, p4_ok, m, "", false),
        ("p4m_type_rebind_bad", p4m, p4m_bad, m, "", true),
        ("p6_clinkage_overlap_bad", p6, p6_bad, mc, "", true),
        ("p6_clinkage_overlap_ok", p6, p6_ok, mc, "", false),
    ];
    let lines = judge(&root, cases);
    let holes: Vec<&String> = lines.iter().filter(|l| l.contains("ORACLE-HOLE") || l.contains("WA!!")).collect();
    assert!(holes.is_empty(), "{}", lines.join("\n"));
}

/// The engine on the same shapes: accepted, clang (with the link oracle), exits,
/// verify.
#[test]
fn zz_review_249r3_engine_rebind_variants() {
    let old_h = "#pragma once\nnamespace legacy { inline int h() { return 1; } }\n";
    let new_h = "#pragma once\nnamespace acme { inline int h() { return 2; } }\n";
    let old_ty = "#pragma once\nnamespace legacy { struct DepT { int v = 1; }; }\n";
    let new_ty = "#pragma once\nnamespace acme { struct DepT { int v = 2; }; }\n";
    let cases: &[(&str, &[(&str, &str)], &[&str], &str)] = &[
        (
            "zz249r3_e_inline_dep",
            &[
                ("dep/old.h", old_h),
                ("dep/new.h", new_h),
                ("m.cpp", "#include \"old.h\"\n#include \"new.h\"\nnamespace legacy { int use() { return h(); } }\nint main() { return legacy::use() - 1; }\n"),
            ],
            &["m.cpp"],
            "",
        ),
        (
            "zz249r3_e_type_dep",
            &[
                ("dep/old.h", old_ty),
                ("dep/new.h", new_ty),
                ("m.cpp", "#include \"old.h\"\n#include \"new.h\"\nnamespace legacy { int use(DepT t) { return t.v; } }\nint main() { return legacy::use({}) - 1; }\n"),
            ],
            &["m.cpp"],
            "",
        ),
        (
            "zz249r3_e_overlap",
            &[
                ("dep/n.h", N_H),
                ("n.cpp", N_CPP),
                ("m.cpp", "#include \"n.h\"\nnamespace legacy { int d() { return 1; } int use() { return d(); } }\nint other() { return acme::d(); }\nint main() { return legacy::use() - 1; }\n"),
            ],
            &["m.cpp", "n.cpp"],
            "stay legacy::d\n",
        ),
        (
            "zz249r3_e_wp4464_static_split",
            &[
                ("dep/y.h", "#pragma once\nnamespace legacy { namespace Y { constexpr bool g(int) { return true; } constexpr bool g(long) { return true; } } }\n"),
                ("dep/h.h", "#pragma once\n#include \"y.h\"\nnamespace legacy { template <class T> int& sig2(decltype(Y::g(T{}))) { static int n = 0; return n; } }\n"),
                ("a.cpp", "#include \"y.h\"\nnamespace legacy { template <class T> bool body2() { using R = decltype(Y::g(T{})); return R{}; } }\n#include \"h.h\"\nint a() { ++legacy::sig2<int>(true); return legacy::body2<int>() ? 0 : 0; }\n"),
                ("m.cpp", "#include \"h.h\"\nint a();\nint main() { a(); return legacy::sig2<int>(true) - 1; }\n"),
            ],
            &["m.cpp", "a.cpp"],
            "",
        ),
        (
            "zz249r3_e_wp4464_owned_y",
            &[
                ("dep/h.h", "#pragma once\nnamespace legacy { namespace Y { constexpr bool g(int) { return true; } constexpr bool g(long) { return true; } } template <class T> int& sig2(decltype(Y::g(T{}))) { static int n = 0; return n; } }\n"),
                ("a.cpp", "#include \"h.h\"\nnamespace legacy { template <class T> bool body2() { using R = decltype(Y::g(T{})); return R{}; } }\nint a() { ++legacy::sig2<int>(true); return legacy::body2<int>() ? 0 : 0; }\n"),
                ("m.cpp", "#include \"h.h\"\nint a();\nint main() { a(); return legacy::sig2<int>(true) - 1; }\n"),
            ],
            &["m.cpp", "a.cpp"],
            "",
        ),
        (
            "zz249r3_e_wp4464_tmpl_g",
            &[
                ("dep/y.h", "#pragma once\nnamespace legacy { namespace Y { template <class U> constexpr bool g(U) { return true; } } }\n"),
                ("dep/h.h", "#pragma once\n#include \"y.h\"\nnamespace legacy { template <class T> int& sig2(decltype(Y::g(T{}))) { static int n = 0; return n; } }\n"),
                ("a.cpp", "#include \"y.h\"\nnamespace legacy { template <class T> bool body2() { using R = decltype(Y::g(T{})); return R{}; } }\n#include \"h.h\"\nint a() { ++legacy::sig2<int>(true); return legacy::body2<int>() ? 0 : 0; }\n"),
                ("m.cpp", "#include \"h.h\"\nint a();\nint main() { a(); return legacy::sig2<int>(true) - 1; }\n"),
            ],
            &["m.cpp", "a.cpp"],
            "",
        ),
        (
            "zz249r3_e_wp4464_tmpl_g_nested",
            &[
                ("dep/h.h", "#pragma once\nnamespace legacy { namespace Y { template <class U> constexpr bool g(U) { return true; } } template <class T> int& sig2(decltype(Y::g(T{}))) { static int n = 0; return n; } }\n"),
                ("a.cpp", "namespace legacy { namespace Y { template <class U> constexpr bool g(U); } template <class T> bool body2() { using R = decltype(Y::g(T{})); return R{}; } }\n#include \"h.h\"\nint a() { ++legacy::sig2<int>(true); return legacy::body2<int>() ? 0 : 0; }\n"),
                ("m.cpp", "#include \"h.h\"\nint a();\nint main() { a(); return legacy::sig2<int>(true) - 1; }\n"),
            ],
            &["m.cpp", "a.cpp"],
            "",
        ),
        (
            "zz249r3_e_friend_redecl",
            &[(
                "m.cpp",
                "namespace legacy { int f(); class S { int v = 3; friend int f(); }; int f() { return S{}.v; } }\nint main() { return legacy::f() - 3; }\n",
            )],
            &["m.cpp"],
            "stay legacy::f\n",
        ),
        (
            "zz249r3_e_unq_redecl_nested",
            &[(
                "m.cpp",
                "namespace legacy { namespace sub { int f(); } }\nnamespace legacy { namespace sub { int f() { return 1; } } }\nint main() { return legacy::sub::f() - 1; }\n",
            )],
            &["m.cpp"],
            "",
        ),
    ];
    let mut out = Vec::new();
    for &(tag, files, mains, policy) in cases {
        let obs: Vec<(&str, &[&str])> = mains.iter().map(|m| (*m, &[][..])).collect();
        let done = converge(tag, files, &obs, policy);
        let Some(e) = done.engine.as_ref() else {
            out.push(format!("{tag}: no engine run"));
            continue;
        };
        let (pre, post) = case_exits(&done, mains);
        let line = format!(
            "{tag}: accepted={} clang_ok={} verified={:?} exit pre={pre:?} post={post:?} refusals={:?}\n{}",
            e.accepted,
            e.clang_ok,
            e.verified,
            e.refusals,
            { let mut t = engine_text(&done, "m.cpp"); if files.iter().any(|(r, _)| *r == "a.cpp") { t.push_str("--- a.cpp\n"); t.push_str(&engine_text(&done, "a.cpp")); } t }
        );
        let silent = e.accepted && e.clang_ok && post != pre;
        let wa = e.accepted && e.verified == Some(true) && post != pre;
        eprintln!("ZZR3E {}{}{line}", if silent { "ORACLE-MISS " } else { "" }, if wa { "WA!! " } else { "" });
        out.push(line);
    }
    eprintln!("{}", out.join("\n"));
}

/// Own mutant `own_no_pattern` (the per-object pattern check of a mapped name
/// dropped) survives the suite: no test has a mapped name whose objects or types
/// change. Here the definition moves from `d.cpp` to `m.cpp` (strict link fine).
#[test]
fn zz_review_249r3_mapped_name_changes_object() {
    let root = test_root("zz249r3_pattern");
    let pre: &[(&str, &str)] = &[
        ("d.cpp", "namespace legacy { int x() { return 1; } }\n"),
        ("m.cpp", "namespace legacy { int x(); }\nint main() { return legacy::x() - 1; }\n"),
    ];
    let post: &[(&str, &str)] = &[
        ("d.cpp", "static int unrelated() { return 0; }\n"),
        ("m.cpp", "namespace acme { int x() { return 1; } }\nint main() { return acme::x() - 1; }\n"),
    ];
    let (got, ..) = link_pair(&root, &("moved_object", pre, post, &["m.cpp", "d.cpp"]));
    assert!(matches!(got, Link::Rejected(_)), "a definition moved to another object linked: {got:?}");
}
