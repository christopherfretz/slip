//! Re-check 2 of WP-249: the mapped link oracle (SF-1 as rebuilt) on hand-written
//! images, and the engine on the shapes where a reference could bind to another
//! existing definition. A wrong image the oracle ends `Linked` is a hole; one
//! verify accepts too is a WA.

use super::*;

/// Writes `files` under `dir`.
fn put(dir: &Path, files: &[(&str, &str)]) {
    for (rel, text) in files {
        std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
        std::fs::write(dir.join(rel), text).unwrap();
    }
}

/// (tag, pre, post, mains, policy, the post image is wrong)
type Img<'a> = (
    &'a str,
    &'a [(&'a str, &'a str)],
    &'a [(&'a str, &'a str)],
    &'a [&'a str],
    &'a str,
    bool,
);

fn judge(base: &Path, cases: &[Img<'_>]) -> Vec<String> {
    let cc = compiler();
    let mut out = Vec::new();
    for &(tag, pre, post, mains, policy, wrong) in cases {
        let (pd, qd) = (base.join(tag).join("pre"), base.join(tag).join("post"));
        put(&pd, pre);
        put(&qd, post);
        let observers: Vec<(String, Vec<String>)> =
            mains.iter().map(|m| ((*m).to_owned(), Vec::new())).collect();
        let v = link_verdict(
            &cc,
            &qd,
            &pd,
            &base.join(tag).join("objs"),
            &observers,
            ("legacy", "acme"),
        );
        let has_main = pre.iter().any(|(_, t)| t.contains("int main("));
        let (e0, e1) =
            if has_main { (exit_of(&pd, mains), exit_of(&qd, mains)) } else { (None, None) };
        let verdict = if verify_target() {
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
            match verify_cli::try_verify(&verify_cli::slip_bin(), &base.join(tag).join("v"), &img)
            {
                Ok(verify_cli::Outcome::Verified) => "verified".to_owned(),
                Ok(o) => format!("{o:?}").chars().take(300).collect(),
                Err(e) => format!("failed {e}").chars().take(300).collect(),
            }
        } else {
            "not run".to_owned()
        };
        let hole = wrong && v == Link::Linked;
        let wa = wrong && verdict == "verified";
        let line = format!(
            "{tag}: {}{}wrong={wrong} link={v:?} exit pre={e0:?} post={e1:?} verify={verdict}",
            if hole { "ORACLE-HOLE " } else { "" },
            if wa { "WA!! " } else { "" },
        );
        eprintln!("ZZR2 {line}");
        out.push(line);
    }
    out
}

const N_H: &str = "#pragma once\nnamespace acme { int d(); }\n";
const N_CPP: &str = "#include \"n.h\"\nnamespace acme { int d() { return 2; } }\n";
const L1_PRE: &str = "#include \"n.h\"\nnamespace legacy { int d() { return 1; } int use() { return d(); } }\nint main() { return legacy::use() - 1; }\n";
const L1_OK: &str = "#include \"n.h\"\nnamespace legacy { int d() { return 1; } }\nnamespace acme { int use() { return legacy::d(); } }\nint main() { return acme::use() - 1; }\n";
const L1_BAD: &str = "#include \"n.h\"\nnamespace legacy { int d() { return 1; } }\nnamespace acme { int use() { return d(); } }\nint main() { return acme::use() - 1; }\n";

const OLD_H: &str = "#pragma once\nnamespace legacy { int x(); }\n";
const NEW_H: &str = "#pragma once\nnamespace acme { int x(); }\n";
const L2_PRE: &str =
    "#include \"old.h\"\n#include \"new.h\"\nnamespace legacy { int use() { return x(); } }\n";
const L2_OK: &str =
    "#include \"old.h\"\n#include \"new.h\"\nnamespace acme { int use() { return legacy::x(); } }\n";
const L2_BAD: &str =
    "#include \"old.h\"\n#include \"new.h\"\nnamespace acme { int use() { return x(); } }\n";

const ACME_RF: &str = "#pragma once\nnamespace acme { template <class T> requires ([] { return true; }()) int rf(T) { return 7; } }\n";
const L3_PRE: &str = "#include \"acme.h\"\nnamespace legacy { template <class T> requires ([] { return true; }()) int rf(T) { return 3; } int use() { return rf(1); } }\nint other() { return acme::rf(2L); }\nint main() { return legacy::use() - 3; }\n";
const L3_OK: &str = "#include \"acme.h\"\nnamespace legacy { template <class T> requires ([] { return true; }()) int rf(T) { return 3; } }\nnamespace acme { int use() { return legacy::rf(1); } }\nint other() { return acme::rf(2L); }\nint main() { return acme::use() - 3; }\n";
const L3_BAD: &str = "#include \"acme.h\"\nnamespace legacy { template <class T> requires ([] { return true; }()) int rf(T) { return 3; } }\nnamespace acme { int use() { return rf(1); } }\nint other() { return acme::rf(2L); }\nint main() { return acme::use() - 3; }\n";

// Explicit instantiation: the header's template moves with an `extern template`,
// the instantiating file is left behind.
const T_H: &str = "#pragma once\nnamespace legacy { template <class T> int t(T) { return 5; } extern template int t<int>(int); }\n";
const T_H2: &str = "#pragma once\nnamespace acme { template <class T> int t(T) { return 5; } extern template int t<int>(int); }\n";
const T_F: &str = "#include \"t.h\"\ntemplate int legacy::t<int>(int);\n";
const T_M: &str = "#include \"t.h\"\nint main() { return legacy::t(1) - 5; }\n";
const T_M2: &str = "#include \"t.h\"\nint main() { return acme::t(1) - 5; }\n";

// A typeinfo split: each TU defines `E` (same tokens, ODR-fine); one TU moved.
const E_A: &str = "namespace legacy { struct E { int v; }; }\nvoid thr() { throw legacy::E{3}; }\n";
const E_A2: &str = "namespace acme { struct E { int v; }; }\nvoid thr() { throw acme::E{3}; }\n";
const E_M: &str = "namespace legacy { struct E { int v; }; }\nvoid thr();\nint main() { try { thr(); } catch (legacy::E& e) { return e.v - 3; } catch (...) { return 9; } return 8; }\n";

// A static local of an inline member function, split.
const K_H: &str = "#pragma once\nnamespace legacy { struct K { static int& c() { static int n = 0; return n; } }; }\n";
const K_B: &str = "#include \"k.h\"\nint bump() { return ++legacy::K::c(); }\n";
const K_B2: &str = "namespace acme { struct K { static int& c() { static int n = 0; return n; } }; }\nint bump() { return ++acme::K::c(); }\n";
const K_M: &str = "#include \"k.h\"\nint bump();\nint main() { bump(); return legacy::K::c() - 1; }\n";

#[test]
fn zz_review_249r2_link_oracle_rebind() {
    let base = common::work_root().join("zz249r2_link_oracle");
    let _ = std::fs::remove_dir_all(&base);
    let m_n: &[&str] = &["m.cpp", "n.cpp"];
    let m: &[&str] = &["m.cpp"];
    let tf: &[&str] = &["m.cpp", "f.cpp"];
    let am: &[&str] = &["m.cpp", "a.cpp"];
    let bm: &[&str] = &["m.cpp", "b.cpp"];
    let l1 = |mm: &'static str| -> Vec<(&'static str, &'static str)> {
        vec![("dep/n.h", N_H), ("n.cpp", N_CPP), ("m.cpp", mm)]
    };
    let l2 = |mm: &'static str| -> Vec<(&'static str, &'static str)> {
        vec![("dep/old.h", OLD_H), ("dep/new.h", NEW_H), ("m.cpp", mm)]
    };
    let l3 = |mm: &'static str| -> Vec<(&'static str, &'static str)> {
        vec![("dep/acme.h", ACME_RF), ("m.cpp", mm)]
    };
    let (l1p, l1o, l1b) = (l1(L1_PRE), l1(L1_OK), l1(L1_BAD));
    let (l2p, l2o, l2b) = (l2(L2_PRE), l2(L2_OK), l2(L2_BAD));
    let (l3p, l3o, l3b) = (l3(L3_PRE), l3(L3_OK), l3(L3_BAD));
    let tp: &[(&str, &str)] = &[("t.h", T_H), ("f.cpp", T_F), ("m.cpp", T_M)];
    let tb: &[(&str, &str)] = &[("t.h", T_H2), ("f.cpp", T_F), ("m.cpp", T_M2)];
    let ep: &[(&str, &str)] = &[("a.cpp", E_A), ("m.cpp", E_M)];
    let eb: &[(&str, &str)] = &[("a.cpp", E_A2), ("m.cpp", E_M)];
    let kp: &[(&str, &str)] = &[("k.h", K_H), ("b.cpp", K_B), ("m.cpp", K_M)];
    let kb: &[(&str, &str)] = &[("k.h", K_H), ("b.cpp", K_B2), ("m.cpp", K_M)];
    let cases: Vec<Img<'_>> = vec![
        ("l1_rebind_def_ok", &l1p, &l1o, m_n, "stay legacy::d\n", false),
        ("l1_rebind_def_bad", &l1p, &l1b, m_n, "stay legacy::d\n", true),
        ("l2_rebind_dep_undef_ok", &l2p, &l2o, m, "", false),
        ("l2_rebind_dep_undef_bad", &l2p, &l2b, m, "", true),
        ("l3_rebind_undemangled_ok", &l3p, &l3o, m, "stay legacy::rf\n", false),
        ("l3_rebind_undemangled_bad", &l3p, &l3b, m, "stay legacy::rf\n", true),
        ("l5_explicit_inst_bad", tp, tb, tf, "", true),
        ("l7_typeinfo_split_bad", ep, eb, am, "", true),
        ("l6_member_static_local_split_bad", kp, kb, bm, "", true),
    ];
    let out = judge(&base, &cases);
    let bad: Vec<&String> = out.iter().filter(|l| l.contains("WA!!")).collect();
    assert!(bad.is_empty(), "{bad:#?}");
}

/// (tag, files, mains, policy)
type Case = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [&'static str],
    &'static str,
);

fn probe(cases: &[Case]) -> Vec<String> {
    let mut out = Vec::new();
    for &(tag, files, mains, policy) in cases {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let obs: Vec<(&str, &[&str])> = mains.iter().map(|m| (*m, &[][..])).collect();
            let done = converge(tag, files, &obs, policy);
            let root = done.fx.tree.root().to_path_buf();
            let has_main = files.iter().any(|(_, t)| t.contains("int main("));
            let pre = if has_main { exit_of(&root.join("zz_epre"), mains) } else { None };
            let Some(e) = done.engine.as_ref() else {
                return format!("{tag}: NO ENGINE (plan error), pre={pre:?}");
            };
            let post = if e.accepted && has_main { exit_of(&e.dir, mains) } else { None };
            let mut img = String::new();
            for (rel, src, _) in &done.fx.sources {
                let t = std::fs::read_to_string(e.dir.join(rel)).unwrap_or_default();
                if t != *src {
                    let _ = write!(img, "\n  --- {rel}\n{t}");
                }
            }
            let wa = e.accepted && e.verified == Some(true) && (!e.clang_ok || post != pre);
            let silent = e.accepted && e.clang_ok && post != pre;
            format!(
                "{tag}: {}{}accepted={} clang_ok={} verified={:?} pre={pre:?} post={post:?} refusals={:?}{img}",
                if wa { "WA!! " } else { "" },
                if silent { "EXIT-DIFF " } else { "" },
                e.accepted,
                e.clang_ok,
                e.verified,
                e.refusals,
            )
        }));
        let line = match r {
            Ok(s) => s,
            Err(p) => {
                let msg = p
                    .downcast_ref::<String>()
                    .cloned()
                    .or_else(|| p.downcast_ref::<&str>().map(|s| (*s).to_owned()))
                    .unwrap_or_default();
                format!("{tag}: PANIC {}", msg.lines().take(12).collect::<Vec<_>>().join(" / "))
            }
        };
        eprintln!("ZZR2 {line}");
        out.push(line);
    }
    out
}

const E1_M: &str = "#include \"old.h\"\n#include \"new.h\"\nnamespace legacy { int use() { return x(); } }\nint main() { return legacy::use() - 1; }\n";
const E1_OLD: &str = "#include \"old.h\"\nint legacy::x() { return 1; }\n";
const E1_NEW: &str = "#include \"new.h\"\nint acme::x() { return 2; }\n";
const E1: &[(&str, &str)] = &[
    ("dep/old.h", OLD_H),
    ("dep/new.h", NEW_H),
    ("dep/old.cpp", E1_OLD),
    ("dep/new.cpp", E1_NEW),
    ("m.cpp", E1_M),
];
// The same with the call through ADL-free qualified forms and a type.
const E1B_OLD_H: &str = "#pragma once\nnamespace legacy { struct T { int v = 1; }; int x(); }\n";
const E1B_NEW_H: &str = "#pragma once\nnamespace acme { struct T { int v = 2; }; int x(); }\n";
const E1B_M: &str = "#include \"old.h\"\n#include \"new.h\"\nnamespace legacy { int use() { T t; return x() + t.v * 10; } }\nint main() { return legacy::use() - 11; }\n";
const E1B: &[(&str, &str)] = &[
    ("dep/old.h", E1B_OLD_H),
    ("dep/new.h", E1B_NEW_H),
    ("dep/old.cpp", E1_OLD),
    ("dep/new.cpp", E1_NEW),
    ("m.cpp", E1B_M),
];
const E2: &[(&str, &str)] = &[("dep/n.h", N_H), ("n.cpp", N_CPP), ("m.cpp", L1_PRE)];
const E3: &[(&str, &str)] = &[("dep/acme.h", ACME_RF), ("m.cpp", L3_PRE)];
// ODR: a dependency's inline `acme::f` and the moving `legacy::f`, in another TU
// (E4) or the same TU (E4b).
const E4_ACME: &str = "#pragma once\nnamespace acme { inline int f() { return 2; } }\n";
const E4_M: &str = "namespace legacy { inline int f() { return 1; } }\nint other();\nint main() { return legacy::f() + other() * 10 - 21; }\n";
const E4_O: &str = "#include \"acme.h\"\nint other() { return acme::f(); }\n";
const E4: &[(&str, &str)] = &[("dep/acme.h", E4_ACME), ("m.cpp", E4_M), ("o.cpp", E4_O)];
const E4B_M: &str = "#include \"acme.h\"\nnamespace legacy { inline int f() { return 1; } }\nint main() { return legacy::f() + acme::f() * 10 - 21; }\n";
const E4B: &[(&str, &str)] = &[("dep/acme.h", E4_ACME), ("m.cpp", E4B_M)];
// A strong dependency definition `acme::g` in its own TU (link collision).
const E4C_ACME_H: &str = "#pragma once\nnamespace acme { int g(); }\n";
const E4C_ACME_CPP: &str = "#include \"acme.h\"\nint acme::g() { return 2; }\n";
const E4C_M: &str = "namespace legacy { int g() { return 1; } }\nint other();\nint main() { return legacy::g() + other() * 10 - 21; }\n";
const E4C_O: &str = "#include \"acme.h\"\nint other() { return acme::g(); }\n";
const E4C: &[(&str, &str)] = &[
    ("dep/acme.h", E4C_ACME_H),
    ("dep/acme.cpp", E4C_ACME_CPP),
    ("m.cpp", E4C_M),
    ("o.cpp", E4C_O),
];

#[test]
fn zz_review_249r2_engine_rebind() {
    let e1m: &[&str] = &["m.cpp", "dep/old.cpp", "dep/new.cpp"];
    let cases: &[Case] = &[
        ("zz249r2_e1_dep_old_new", E1, e1m, ""),
        ("zz249r2_e1b_dep_old_new_type", E1B, e1m, ""),
        ("zz249r2_e2_stay_d_new_root_d", E2, &["m.cpp", "n.cpp"], "stay legacy::d\n"),
        ("zz249r2_e3_stay_rf_undemangled", E3, &["m.cpp"], "stay legacy::rf\n"),
        ("zz249r2_e4_odr_other_tu", E4, &["m.cpp", "o.cpp"], ""),
        ("zz249r2_e4b_odr_same_tu", E4B, &["m.cpp"], ""),
        ("zz249r2_e4c_strong_collision", E4C, &["m.cpp", "o.cpp", "dep/acme.cpp"], ""),
    ];
    let out = probe(cases);
    let bad: Vec<&String> = out.iter().filter(|l| l.contains("WA!!")).collect();
    assert!(bad.is_empty(), "{bad:#?}");
}
