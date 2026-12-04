//! Re-check 1 of WP-249: R4 as rebuilt (always `inline_view`), probed with clang 19,
//! linking and, in the verify target, `slip verify`. A case verify accepts whose image
//! clang rejects, does not link, or exits other than the pre image is a WA.

use super::*;

/// (tag, files, mains, policy)
type Case = (
    &'static str,
    &'static [(&'static str, &'static str)],
    &'static [&'static str],
    &'static str,
);

fn probe(rule_: Option<(&str, &str)>, cases: &[Case]) -> Vec<String> {
    let mut out = Vec::new();
    for &(tag, files, mains, policy) in cases {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let obs: Vec<(&str, &[&str])> = mains.iter().map(|m| (*m, &[][..])).collect();
            let done = match rule_ {
                None => converge(tag, files, &obs, policy),
                Some((f, t)) => {
                    let r = MigrateRule::parse(f, t).unwrap();
                    converge_fx(tag, Fixture::build_rule(tag, &r, files, &obs), policy)
                }
            };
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
                format!("{tag}: PANIC {}", msg.lines().take(8).collect::<Vec<_>>().join(" / "))
            }
        };
        eprintln!("ZZR1 {line}");
        out.push(line);
    }
    out
}

const M: &[&str] = &["m.cpp"];

const DEPTHS: &str = "inline int f() { return 7; }\nnamespace legacy { inline namespace v1 { inline namespace v2 { inline int f() { return 1; } } } }\nnamespace legacy { inline int g() { return f() + v2::f() * 10 + v1::f() * 100; } }\nint main() { return legacy::f() + legacy::v1::f() + legacy::v1::v2::f() + legacy::g() - 114; }\n";

const INLINE_ROOT: &str = "inline namespace legacy { inline int f(int) { return 1; } inline int h() { return 3; } }\ninline int f(long) { return 2; }\ninline int u() { return f(1) + h() + legacy::h(); }\nint main() { return u() - 7; }\n";

const STAYING_INLINE: &str = "namespace keep { inline namespace v1 { inline int f() { return 1; } } }\nnamespace legacy { namespace keep { inline int f() { return 5; } } }\nnamespace legacy { inline int g() { return ::keep::f(); } inline int k() { return keep::f(); } }\nint main() { return legacy::g() + legacy::k() - 6; }\n";

const INNER_STAYING: &str = "namespace legacy { namespace s { inline namespace v1 { inline int f() { return 1; } } } }\nnamespace legacy { inline int g() { return s::f(); } }\nint main() { return legacy::g() - 1; }\n";

const OVL_ONLY_INLINE: &str = "namespace legacy { inline namespace v1 { inline int f(int) { return 1; } } inline int f(double) { return 2; } }\nnamespace legacy { inline int g() { return f(1) * 10 + f(1.0); } }\nint main() { return legacy::g() + legacy::f(1) * 100 - 113; }\n";

const DIRECTIVE: &str = "inline int f(long) { return 9; }\nnamespace legacy { inline namespace v1 { inline int f(int) { return 1; } } }\nusing namespace legacy;\ninline int u() { return f(1); }\nnamespace z { using namespace legacy::v1; inline int w() { return f(1); } }\nint main() { return u() + z::w() - 2; }\n";

const ADL: &str = "namespace legacy { inline namespace v1 { struct S {}; inline int f(S) { return 1; } } inline int f(int) { return 3; } }\ntemplate <class T> int f(T) { return 2; }\ninline int u() { legacy::S s; return f(s); }\nnamespace legacy { inline int g() { S s; return f(s) + f(0); } }\nint main() { return u() + legacy::g() - 5; }\n";

const SPEC: &str = "namespace legacy { inline namespace v1 { template <class T> struct X { static constexpr int v = 1; }; template <class T> int h(T) { return 1; } } }\ntemplate <> struct legacy::X<int> { static constexpr int v = 2; };\ntemplate <> int legacy::h<int>(int) { return 2; }\nnamespace legacy { template <> struct X<char> { static constexpr int v = 3; }; }\nint main() { return legacy::X<int>::v + legacy::h(1) + legacy::X<char>::v - 7; }\n";

const ALIAS: &str = "namespace legacy { inline namespace v1 { inline int f() { return 1; } } inline int k() { return 2; } }\nnamespace V = legacy::v1;\nnamespace L = legacy;\ninline int u() { return V::f() + L::f() + L::k(); }\nint main() { return u() - 4; }\n";

const MACRO: &str = "#define NS legacy\n#define LF legacy::f\n#define V1 v1\nnamespace legacy { inline namespace v1 { inline int f() { return 1; } } }\ninline int u() { return NS::f() + LF() + legacy::V1::f(); }\nint main() { return u() - 3; }\n";

const MACRO_INL: &str = "#define INL inline\nnamespace legacy { INL namespace v1 { inline int f() { return 1; } } }\ninline int f() { return 7; }\nnamespace legacy { inline int g() { return f(); } }\nint main() { return legacy::g() + legacy::f() - 2; }\n";

#[test]
fn zz_review_249r1_r4() {
    let cases: &[Case] = &[
        ("zz249r1_depths_all", &[("m.cpp", DEPTHS)], M, ""),
        ("zz249r1_depths_f_stays", &[("m.cpp", DEPTHS)], M, "stay legacy::v1::v2::f\n"),
        ("zz249r1_depths_g_stays", &[("m.cpp", DEPTHS)], M, "stay legacy::g\n"),
        ("zz249r1_inline_root_all", &[("m.cpp", INLINE_ROOT)], M, ""),
        ("zz249r1_inline_root_f_stays", &[("m.cpp", INLINE_ROOT)], M, "stay legacy::f\n"),
        ("zz249r1_inline_root_h_stays", &[("m.cpp", INLINE_ROOT)], M, "stay legacy::h\n"),
        ("zz249r1_staying_inline", &[("m.cpp", STAYING_INLINE)], M, ""),
        ("zz249r1_staying_inline_k", &[("m.cpp", STAYING_INLINE)], M, "stay legacy::keep::f\n"),
        ("zz249r1_inner_staying", &[("m.cpp", INNER_STAYING)], M, "stay legacy::s::v1::f\n"),
        ("zz249r1_inner_staying_g", &[("m.cpp", INNER_STAYING)], M, "stay legacy::g\n"),
        ("zz249r1_ovl_only_inline_all", &[("m.cpp", OVL_ONLY_INLINE)], M, ""),
        ("zz249r1_ovl_inline_stays", &[("m.cpp", OVL_ONLY_INLINE)], M, "stay legacy::v1::f\n"),
        ("zz249r1_ovl_outer_stays", &[("m.cpp", OVL_ONLY_INLINE)], M, "stay legacy::f\n"),
        ("zz249r1_directive_all", &[("m.cpp", DIRECTIVE)], M, ""),
        ("zz249r1_directive_f_stays", &[("m.cpp", DIRECTIVE)], M, "stay legacy::v1::f\n"),
        ("zz249r1_adl_all", &[("m.cpp", ADL)], M, ""),
        ("zz249r1_adl_s_stays", &[("m.cpp", ADL)], M, "stay legacy::v1::S\n"),
        ("zz249r1_adl_f_stays", &[("m.cpp", ADL)], M, "stay legacy::v1::f\n"),
        ("zz249r1_adl_g_stays", &[("m.cpp", ADL)], M, "stay legacy::g\n"),
        ("zz249r1_spec_all", &[("m.cpp", SPEC)], M, ""),
        ("zz249r1_spec_x_stays", &[("m.cpp", SPEC)], M, "stay legacy::v1::X\nstay legacy::v1::h\n"),
        ("zz249r1_alias_all", &[("m.cpp", ALIAS)], M, ""),
        ("zz249r1_alias_f_stays", &[("m.cpp", ALIAS)], M, "stay legacy::v1::f\n"),
        ("zz249r1_alias_k_stays", &[("m.cpp", ALIAS)], M, "stay legacy::k\n"),
        ("zz249r1_macro_all", &[("m.cpp", MACRO)], M, ""),
        ("zz249r1_macro_inl_all", &[("m.cpp", MACRO_INL)], M, ""),
        ("zz249r1_macro_inl_g_stays", &[("m.cpp", MACRO_INL)], M, "stay legacy::g\n"),
        ("zz249r1_macro_inl_f_stays", &[("m.cpp", MACRO_INL)], M, "stay legacy::v1::f\n"),
    ];
    let out = probe(None, cases);
    let bad: Vec<&String> = out.iter().filter(|l| l.contains("WA!!")).collect();
    assert!(bad.is_empty(), "{bad:#?}");
}

const LH: &str = "#pragma once\nnamespace legacy { inline namespace v1 { int f(); extern int d; template <class T> int t(T); inline int& c() { static int n = 0; return n; } } }\n";
const LF_CPP: &str = "#include \"l.h\"\nint legacy::f() { return 3; }\nint legacy::d = 4;\ntemplate <class T> int legacy::t(T) { return 5; }\ntemplate int legacy::t<int>(int);\nint bump() { return ++legacy::c(); }\n";
const LM_CPP: &str = "#include \"l.h\"\nint bump();\nint main() { bump(); return legacy::f() + legacy::d + legacy::t(1) + legacy::c() - 13; }\n";
const LINK_FILES: &[(&str, &str)] = &[("l.h", LH), ("f.cpp", LF_CPP), ("m.cpp", LM_CPP)];

const WH: &str = "#pragma once\nnamespace legacy { __attribute__((weak)) int w(); inline int has() { return &w ? w() : 9; } }\n";
const WD_CPP: &str = "#include \"w.h\"\nnamespace legacy { int w() { return 1; } }\n";
const WM_CPP: &str = "#include \"w.h\"\nint main() { return legacy::has() - 1; }\n";
const WEAK_FILES: &[(&str, &str)] = &[("w.h", WH), ("d.cpp", WD_CPP), ("m.cpp", WM_CPP)];

const CH: &str = "#pragma once\nnamespace legacy { extern \"C\" int cf(); inline int via() { return cf(); } }\n";
const CD_CPP: &str = "extern \"C\" int cf() { return 2; }\n";
const CM_CPP: &str = "#include \"c.h\"\nint main() { return legacy::cf() + legacy::via() - 4; }\n";
const C_FILES: &[(&str, &str)] = &[("c.h", CH), ("d.cpp", CD_CPP), ("m.cpp", CM_CPP)];

#[test]
fn zz_review_249r1_link() {
    let two: &[&str] = &["m.cpp", "f.cpp"];
    let wd: &[&str] = &["m.cpp", "d.cpp"];
    let cases: &[Case] = &[
        ("zz249r1_link_all", LINK_FILES, two, ""),
        ("zz249r1_link_f_stays", LINK_FILES, two, "stay legacy::v1::f\n"),
        ("zz249r1_link_d_stays", LINK_FILES, two, "stay legacy::v1::d\n"),
        ("zz249r1_link_t_stays", LINK_FILES, two, "stay legacy::v1::t\n"),
        ("zz249r1_link_c_stays", LINK_FILES, two, "stay legacy::v1::c\n"),
        ("zz249r1_weak_all", WEAK_FILES, wd, ""),
        ("zz249r1_weak_w_stays", WEAK_FILES, wd, "stay legacy::w\n"),
        ("zz249r1_weak_has_stays", WEAK_FILES, wd, "stay legacy::has\n"),
        ("zz249r1_extern_c_all", C_FILES, wd, ""),
        ("zz249r1_extern_c_cf_stays", C_FILES, wd, "stay legacy::cf\n"),
    ];
    let out = probe(None, cases);
    let bad: Vec<&String> = out.iter().filter(|l| l.contains("WA!!")).collect();
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Writes `files` under `dir`.
fn put(dir: &Path, files: &[(&str, &str)]) {
    for (rel, text) in files {
        std::fs::create_dir_all(dir.join(rel).parent().unwrap()).unwrap();
        std::fs::write(dir.join(rel), text).unwrap();
    }
}

/// The link oracle on hand-written wrong images (Q4): each `post` is an image no
/// correct migration writes (a definition renamed away from a staying use, a COMDAT
/// split); the line says whether `link_verdict` rejects it and how the run differs.
#[test]
fn zz_review_249r1_link_oracle() {
    let base = std::path::PathBuf::from(std::env::var("SLIP_TEST_ROOT").unwrap_or_else(|_| "/build/slip-helper/zz-review-249r1".into())).join("zz249r1_link_oracle");
    let _ = std::fs::remove_dir_all(&base);
    let cc = compiler();
    type Img<'a> = (&'a str, &'a [(&'a str, &'a str)], &'a [(&'a str, &'a str)], &'a [&'a str]);
    let weak_pre: &[(&str, &str)] = &[
        ("w.h", "#pragma once\nnamespace legacy { __attribute__((weak)) int w(); }\n"),
        ("d.cpp", "#include \"w.h\"\nnamespace legacy { int w() { return 1; } }\n"),
        ("m.cpp", "#include \"w.h\"\nint main() { return (&legacy::w ? legacy::w() : 9) - 1; }\n"),
    ];
    let weak_post: &[(&str, &str)] = &[
        ("w.h", "#pragma once\nnamespace legacy { __attribute__((weak)) int w(); }\n"),
        ("d.cpp", "namespace acme { int w() { return 1; } }\n"),
        ("m.cpp", "#include \"w.h\"\nint main() { return (&legacy::w ? legacy::w() : 9) - 1; }\n"),
    ];
    let weakdef_pre: &[(&str, &str)] = &[
        ("d.cpp", "namespace legacy { int w() { return 1; } }\n"),
        ("e.cpp", "namespace legacy { __attribute__((weak)) int w() { return 9; } }\n"),
        ("m.cpp", "namespace legacy { int w(); }\nint main() { return legacy::w() - 1; }\n"),
    ];
    let weakdef_post: &[(&str, &str)] = &[
        ("d.cpp", "namespace acme { int w() { return 1; } }\n"),
        ("e.cpp", "namespace legacy { __attribute__((weak)) int w() { return 9; } }\n"),
        ("m.cpp", "namespace legacy { int w(); }\nint main() { return legacy::w() - 1; }\n"),
    ];
    let comdat_pre: &[(&str, &str)] = &[
        ("c.h", "#pragma once\nnamespace legacy { inline int& c() { static int n = 0; return n; } }\n"),
        ("b.cpp", "#include \"c.h\"\nint bump() { return ++legacy::c(); }\n"),
        ("m.cpp", "#include \"c.h\"\nint bump();\nint main() { bump(); return legacy::c() - 1; }\n"),
    ];
    let comdat_post: &[(&str, &str)] = &[
        ("c.h", "#pragma once\nnamespace legacy { inline int& c() { static int n = 0; return n; } }\n"),
        ("b.cpp", "namespace acme { inline int& c() { static int n = 0; return n; } }\nint bump() { return ++acme::c(); }\n"),
        ("m.cpp", "#include \"c.h\"\nint bump();\nint main() { bump(); return legacy::c() - 1; }\n"),
    ];
    // Undefined-count fallback: the pre image leaves `legacy::a()` and a dependency's
    // `acme::a()` undefined; the post folds them into one and leaves `legacy::b()`
    // undefined (its definition renamed away from its staying use).
    let count_pre: &[(&str, &str)] = &[
        ("m.cpp", "namespace acme { int a(); }\nnamespace legacy { int a(); int b(); }\nint use() { return acme::a() + legacy::a() + legacy::b(); }\n"),
        ("d.cpp", "namespace legacy { int b() { return 2; } }\n"),
    ];
    let count_post: &[(&str, &str)] = &[
        ("m.cpp", "namespace acme { int a(); }\nnamespace legacy { int b(); }\nint use() { return acme::a() + acme::a() + legacy::b(); }\n"),
        ("d.cpp", "namespace acme { int b() { return 2; } }\n"),
    ];
    let cases: &[Img<'_>] = &[
        ("weak_undef", weak_pre, weak_post, &["m.cpp", "d.cpp"]),
        ("weak_def", weakdef_pre, weakdef_post, &["m.cpp", "d.cpp", "e.cpp"]),
        ("comdat_split", comdat_pre, comdat_post, &["m.cpp", "b.cpp"]),
        ("count_fold", count_pre, count_post, &["m.cpp", "d.cpp"]),
    ];
    for &(tag, pre, post, mains) in cases {
        let (pd, qd) = (base.join(tag).join("pre"), base.join(tag).join("post"));
        put(&pd, pre);
        put(&qd, post);
        let observers: Vec<(String, Vec<String>)> =
            mains.iter().map(|m| ((*m).to_owned(), Vec::new())).collect();
        let v = link_verdict(&cc, &qd, &pd, &base.join(tag).join("objs"), &observers, ("legacy", "acme"));
        let has_main = pre.iter().any(|(_, t)| t.contains("int main("));
        let (e0, e1) = if has_main { (exit_of(&pd, mains), exit_of(&qd, mains)) } else { (None, None) };
        let hole = v == Link::Linked && (e0 != e1 || !has_main);
        eprintln!("ZZR1 link_oracle {tag}: {}verdict={v:?} exit pre={e0:?} post={e1:?}", if hole { "FALSE-ACCEPT " } else { "" });
    }
}

// Second pass: every stayer in its own opening, so the plan reaches the requalifier
// instead of K6a's `h_violation` (a mixed opening).

const LH2: &str = "#pragma once\nnamespace legacy { inline namespace v1 { int f(); } }\nnamespace legacy { inline namespace v1 { extern int d; } }\nnamespace legacy { inline namespace v1 { template <class T> int t(T); } }\nnamespace legacy { inline namespace v1 { inline int& c() { static int n = 0; return n; } } }\n";
const LF2_CPP: &str = "#include \"l.h\"\nint legacy::f() { return 3; }\nint legacy::d = 4;\ntemplate <class T> int legacy::t(T) { return 5; }\ntemplate int legacy::t<int>(int);\nint bump() { return ++legacy::c(); }\n";
const LF2N_CPP: &str = "#include \"l.h\"\nnamespace legacy { int f() { return 3; } }\nnamespace legacy { int d = 4; }\nnamespace legacy { template <class T> int t(T) { return 5; } template int t<int>(int); }\nint bump() { return ++legacy::c(); }\n";
const LINK2: &[(&str, &str)] = &[("l.h", LH2), ("f.cpp", LF2_CPP), ("m.cpp", LM_CPP)];
const LINK2N: &[(&str, &str)] = &[("l.h", LH2), ("f.cpp", LF2N_CPP), ("m.cpp", LM_CPP)];

const ROOT2: &str = "inline namespace legacy { inline int f(int) { return 1; } }\ninline namespace legacy { inline int h() { return 3; } }\ninline int f(long) { return 2; }\ninline int u() { return f(1) + h() + legacy::h(); }\nint main() { return u() - 7; }\n";

const WH2: &str = "#pragma once\nnamespace legacy { __attribute__((weak)) int w(); }\nnamespace legacy { inline int has() { return &w ? w() : 9; } }\n";
const WEAK2: &[(&str, &str)] = &[("w.h", WH2), ("d.cpp", WD_CPP), ("m.cpp", WM_CPP)];

const OVL2: &str = "namespace legacy { inline namespace v1 { inline int f(int) { return 1; } } }\nnamespace legacy { inline int f(double) { return 2; } }\nnamespace legacy { inline int g() { return f(1) * 10 + f(1.0); } }\nint main() { return legacy::g() + legacy::f(1) * 100 + legacy::f(2.0) - 115; }\n";

const ADL2: &str = "namespace legacy { inline namespace v1 { struct S {}; } }\nnamespace legacy { inline namespace v1 { inline int f(S) { return 1; } } }\nnamespace legacy { inline int f(int) { return 3; } }\ntemplate <class T> int f(T) { return 2; }\ninline int u() { legacy::S s; return f(s); }\nnamespace legacy { inline int g() { S s; return f(s) + f(0); } }\nint main() { return u() + legacy::g() - 5; }\n";

const ALIAS2: &str = "namespace legacy { inline namespace v1 { inline int f() { return 1; } } }\nnamespace legacy { inline int k() { return 2; } }\nnamespace V = legacy::v1;\nnamespace L = legacy;\ninline int u() { return V::f() + L::f() + L::k(); }\nint main() { return u() - 4; }\n";

const DIR2: &str = "inline int f(long) { return 9; }\nnamespace legacy { inline namespace v1 { inline int f(int) { return 1; } } }\nnamespace legacy { inline int f(char) { return 5; } }\nusing namespace legacy;\ninline int u() { return f(1) + f('c'); }\nint main() { return u() - 6; }\n";

#[test]
fn zz_review_249r1_r4_split_openings() {
    let two: &[&str] = &["m.cpp", "f.cpp"];
    let wd: &[&str] = &["m.cpp", "d.cpp"];
    let cases: &[Case] = &[
        ("zz249r1s_link_all", LINK2, two, ""),
        ("zz249r1s_link_f_stays", LINK2, two, "stay legacy::v1::f\n"),
        ("zz249r1s_link_d_stays", LINK2, two, "stay legacy::v1::d\n"),
        ("zz249r1s_link_t_stays", LINK2, two, "stay legacy::v1::t\n"),
        ("zz249r1s_link_c_stays", LINK2, two, "stay legacy::v1::c\n"),
        ("zz249r1s_linkn_all", LINK2N, two, ""),
        ("zz249r1s_linkn_f_stays", LINK2N, two, "stay legacy::v1::f\n"),
        ("zz249r1s_linkn_d_stays", LINK2N, two, "stay legacy::v1::d\n"),
        ("zz249r1s_linkn_t_stays", LINK2N, two, "stay legacy::v1::t\n"),
        ("zz249r1s_root_f_stays", &[("m.cpp", ROOT2)], M, "stay legacy::f\n"),
        ("zz249r1s_root_h_stays", &[("m.cpp", ROOT2)], M, "stay legacy::h\n"),
        ("zz249r1s_weak_all", WEAK2, wd, ""),
        ("zz249r1s_weak_w_stays", WEAK2, wd, "stay legacy::w\n"),
        ("zz249r1s_weak_has_stays", WEAK2, wd, "stay legacy::has\n"),
        ("zz249r1s_ovl_all", &[("m.cpp", OVL2)], M, ""),
        ("zz249r1s_ovl_inline_stays", &[("m.cpp", OVL2)], M, "stay legacy::v1::f\n"),
        ("zz249r1s_ovl_outer_stays", &[("m.cpp", OVL2)], M, "stay legacy::f\n"),
        ("zz249r1s_adl_all", &[("m.cpp", ADL2)], M, ""),
        ("zz249r1s_adl_s_stays", &[("m.cpp", ADL2)], M, "stay legacy::v1::S\n"),
        ("zz249r1s_adl_f_stays", &[("m.cpp", ADL2)], M, "stay legacy::v1::f\n"),
        ("zz249r1s_adl_fint_stays", &[("m.cpp", ADL2)], M, "stay legacy::f\n"),
        ("zz249r1s_alias_all", &[("m.cpp", ALIAS2)], M, ""),
        ("zz249r1s_alias_f_stays", &[("m.cpp", ALIAS2)], M, "stay legacy::v1::f\n"),
        ("zz249r1s_alias_k_stays", &[("m.cpp", ALIAS2)], M, "stay legacy::k\n"),
        ("zz249r1s_dir_all", &[("m.cpp", DIR2)], M, ""),
        ("zz249r1s_dir_v1f_stays", &[("m.cpp", DIR2)], M, "stay legacy::v1::f\n"),
        ("zz249r1s_dir_fchar_stays", &[("m.cpp", DIR2)], M, "stay legacy::f\n"),
    ];
    let out = probe(None, cases);
    let bad: Vec<&String> = out.iter().filter(|l| l.contains("WA!!")).collect();
    assert!(bad.is_empty(), "{bad:#?}");
}
