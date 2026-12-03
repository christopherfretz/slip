//! Review-254c probes (independent reviewer, WP-254 fix round 2, design 254r). Child of
//! `prev.rs` (the round-1 and re-check b probes), so its helpers are in scope. Every
//! probe prints its facts (`ZZ254C`) and asserts the answer the design (or C++) requires.

use super::*;

/// The reasons of `name` (empty when it is not in the stay set or has no key).
fn rs(d: &Done, name: &str) -> Vec<StayReason> {
    let names = d.fx.names();
    let k = names.get(name).copied().or_else(|| {
        let mut hits = names.iter().filter(|(n, _)| n.split('(').next() == Some(name));
        match (hits.next(), hits.next()) {
            (Some((_, k)), None) => Some(*k),
            _ => None,
        }
    });
    match k {
        Some(k) => d.out.stay_set.get(&k).map(<[StayReason]>::to_vec).unwrap_or_default(),
        None => {
            eprintln!("ZZ254C rs: no single entity `{name}` in {:?}", names.keys());
            vec![]
        }
    }
}

/// What the real pipeline (`migrate_driver::run_case`: fold, plan, reduce, apply) did with
/// a case, and clang 19's verdict on its post image.
#[allow(dead_code, reason = "fields printed")]
#[derive(Debug)]
struct Drv {
    fold_error: Option<String>,
    accepted: Option<bool>,
    refusals: Vec<String>,
    post_ok: bool,
    diags: String,
    posts: String,
}

/// [`zz_drv`] with observer arguments and a policy file.
fn drv(
    tag: &str,
    files: &[(&str, &str)],
    lists: &str,
    tus: &[&str],
    args: &[&str],
    policy: Option<&str>,
) -> Drv {
    let case = common::work_root().join(format!("zz254c-case-{tag}-{}", std::process::id()));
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
    let r = match common::migrate_driver::run_case(&case) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("ZZ254C DRV {tag}: driver error {e}");
            return Drv {
                fold_error: Some(format!("driver: {e}")),
                accepted: None,
                refusals: vec![],
                post_ok: false,
                diags: String::new(),
                posts: String::new(),
            };
        }
    };
    let post_dir = case.join("zz_post");
    let mut posts = Vec::new();
    for (rel, bytes) in &r.actual_post {
        let p = post_dir.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        posts.push(format!("--- {rel}\n{}", String::from_utf8_lossy(bytes)));
    }
    let cc = compiler();
    let mut ok_all = true;
    let mut diags = String::new();
    for tu in tus {
        let (ok, d) = clang(&cc, &case.join("pre"), tu, args);
        assert!(ok, "{tag}: pre {tu} does not compile: {d}");
        let (ok, d) = clang(&cc, &post_dir, tu, args);
        ok_all &= ok;
        diags.push_str(&d);
    }
    let d = Drv {
        fold_error: r.fold_error.clone(),
        accepted: r.edit_set.as_ref().map(|e| e.state == slip_model::editset::SetState::Accepted),
        refusals: r.rendered_refusals.iter().cloned().collect(),
        post_ok: ok_all,
        diags,
        posts: posts.join("\n"),
    };
    eprintln!(
        "ZZ254C DRV {tag}: fold_error={:?} accepted={:?} refusals={:?} post_compiles={}\n{}\n{}",
        d.fold_error, d.accepted, d.refusals, d.post_ok, d.diags, d.posts
    );
    d
}

/// The fold to convergence (refusal pins added), printed.
fn conv(tag: &str, files: &[(&str, &str)], obs: &[(&str, &[&str])], policy: &str) -> Done {
    let d = converge(tag, files, obs, policy);
    eprintln!("ZZ254C FOLD {tag}:\n{}", d.summary());
    d
}

/// The fold to convergence over a fixture built with `rule`.
fn conv_rule(
    tag: &str,
    rule: &MigrateRule,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
) -> Result<Done, String> {
    let fx = Fixture::try_build_rule(tag, rule, files, obs, "c++20")?;
    let d = converge_fx(tag, fx, "");
    eprintln!("ZZ254C FOLD {tag}:\n{}", d.summary());
    Ok(d)
}

fn ok_or_closed(d: &Drv) -> bool {
    // Fails closed: refused, or no apply, or the post does not compile (verify rejects).
    d.fold_error.is_some() || d.accepted == Some(false) || !d.post_ok
}

// ===================================================================================
// Q2: keyword-only opening (`#define NS namespace` in a rebuilt file, name owned).

const KW_A_CPP: &str = "#include \"a.h\"\nint main() { return legacy::k() + legacy::k2(); }\n";

fn kw_a_h(inc: bool, opener: &str) -> String {
    let inc = if inc { "#include \"gen/m.h\"\n" } else { "" };
    format!(
        "#pragma once\n{inc}{opener} legacy {{ inline int k() {{ return 1; }} inline int k2() {{ return 2; }} }}\n"
    )
}

#[test]
fn zz_review254c_q2_kw_only_real_pipeline() {
    let mut bad = Vec::new();
    for (tag, m, inc, opener, args) in [
        ("kw_plain", "#define NS namespace\n", true, "NS", &[][..]),
        ("kw_forced", "#define NS namespace\n", false, "NS", &["-include", "gen/m.h"][..]),
        ("kw_nested_gen", "#define NS0 namespace\n#define NS NS0\n", true, "NS", &[][..]),
        ("kw_inline", "#define NS inline namespace\n", true, "NS", &[][..]),
    ] {
        let m = format!("#pragma once\n{m}");
        let a_h = kw_a_h(inc, opener);
        let files = [("gen/m.h", m.as_str()), ("a.h", a_h.as_str()), ("a.cpp", KW_A_CPP)];
        for (sub, pol) in [("movers", None), ("split", Some("stay legacy::k\n"))] {
            let t = format!("{tag}_{sub}");
            let d = drv(&t, &files, "rebuilt: gen\n", &["a.cpp"], args, pol);
            if d.fold_error.is_some() || !d.post_ok {
                bad.push(t);
            }
        }
    }
    // Nested through an owned macro: `#define MYNS NS` in the owned header.
    let m = "#pragma once\n#define NS namespace\n";
    let a_h = "#pragma once\n#include \"gen/m.h\"\n#define MYNS NS\n\
               MYNS legacy { inline int k() { return 1; } inline int k2() { return 2; } }\n";
    let files = [("gen/m.h", m), ("a.h", a_h), ("a.cpp", KW_A_CPP)];
    for (sub, pol) in [("movers", None), ("split", Some("stay legacy::k\n"))] {
        let t = format!("kw_nested_owned_{sub}");
        let d = drv(&t, &files, "rebuilt: gen\n", &["a.cpp"], &[], pol);
        if d.fold_error.is_some() || !d.post_ok {
            bad.push(t);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// The fold's answer for the keyword-only shapes, and the verify verdict of the test
/// renderer's image (the verify target only).
#[test]
fn zz_review254c_q2_kw_only_fold_and_verify() {
    for (tag, m, inc, args, policy) in [
        ("zz254c_kw_inline_split", "#define NS inline namespace\n", true, &[][..], "stay k\n"),
        ("zz254c_kw_forced_split", "#define NS namespace\n", false, &["-include", "gen/m.h"][..], "stay legacy::k\n"),
    ] {
        let m = format!("#pragma once\n{m}");
        let inc = if inc { "#include \"gen/m.h\"\n" } else { "" };
        let a_h = format!(
            "#pragma once\n{inc}NS legacy {{ inline int k() {{ return 1; }} inline int k2() {{ return 2; }} }}\n"
        );
        let a = if tag.contains("inline") {
            "#include \"a.h\"\nint main() { return $(legacy::k|k)() + $(legacy::k2|k2)(); }\n"
        } else {
            "#include \"a.h\"\nint main() { return $(legacy::k|legacy::k)() + $(legacy::k2|legacy::k2)(); }\n"
        };
        let files = [("gen/m.h", m.as_str()), ("a.h", a_h.as_str()), ("a.cpp", a)];
        let obs: Vec<(&str, &[&str])> = vec![("a.cpp", args)];
        let d = conv(tag, &files, &obs, policy);
        assert!(rs(&d, "legacy::k2()").is_empty() && rs(&d, "k2()").is_empty(), "{tag}");
        run(tag, &files, &obs, policy);
    }
}

/// A rebuilt macro that closes one opening and opens the next (`} namespace`): the `}` of
/// the first opening is macro text.
#[test]
fn zz_review254c_q2_kw_macro_closes_and_opens() {
    let m = "#pragma once\n#define NEXT } namespace\n";
    let a_h = "#pragma once\n#include \"gen/m.h\"\n\
               namespace legacy { inline int k() { return 1; } NEXT legacy { inline int k2() { return 2; } }\n";
    let files = [("gen/m.h", m), ("a.h", a_h), ("a.cpp", KW_A_CPP)];
    let mut bad = Vec::new();
    for (sub, pol) in [("movers", None), ("split", Some("stay legacy::k\n")), ("split2", Some("stay legacy::k2\n"))] {
        let t = format!("kw_next_{sub}");
        let d = drv(&t, &files, "rebuilt: gen\n", &["a.cpp"], &[], pol);
        if d.fold_error.is_none() && d.accepted == Some(true) && !d.post_ok {
            bad.push(t);
        }
    }
    assert!(bad.is_empty(), "accepted with a broken post: {bad:?}");
}

// ===================================================================================
// Q3: V/WA hunt on F1.

const API: &str = "#pragma once\nnamespace legacy { int q(); int mv(); }\n";
const A_TAIL: &str = "namespace legacy { int mv() { return 2; } }\n\
                      int main() { return $(legacy::q|legacy::q)() + $(legacy::mv|legacy::mv)(); }\n";
const A_TAIL_PLAIN: &str = "namespace legacy { int mv() { return 2; } }\n\
                            int main() { return legacy::q() + legacy::mv(); }\n";

/// A B-qual row whose qualifier is a macro argument that passes through two rebuilt
/// macros (owned text: not S1g, c04's class); and the reverse, an argument written in a
/// rebuilt macro body passed to an owned macro (rebuilt text: S1g).
#[test]
fn zz_review254c_q3_arg_through_two_macros() {
    // (tag, gen/m.h, owned macros, invocation, expect S1g)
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
    let mut bad = Vec::new();
    for (tag, gtxt, owned, inv, s1g) in rows {
        let m = format!("#pragma once\n{gtxt}");
        let a = format!("#include \"api.h\"\n#include \"gen/m.h\"\n{owned}{inv}\n{A_TAIL}");
        let files = [("api.h", API), ("gen/m.h", m.as_str()), ("a.cpp", a.as_str())];
        let d = conv(&format!("zz254c_{tag}"), &files, &one("a.cpp"), "");
        let r = rs(&d, "legacy::q()");
        let got = r.contains(&StayReason::S1gGenerated);
        eprintln!("ZZ254C {tag}: q reasons {r:?} (expect S1g={s1g})");
        if got != s1g {
            bad.push(format!("{tag}: {r:?}"));
        }
        let a = format!("#include \"api.h\"\n#include \"gen/m.h\"\n{owned}{inv}\n{A_TAIL_PLAIN}");
        let files = [("api.h", API), ("gen/m.h", m.as_str()), ("a.cpp", a.as_str())];
        let dr = drv(tag, &files, "rebuilt: gen\n", &["a.cpp"], &[], None);
        if !s1g && !ok_or_closed(&dr) {
            bad.push(format!("{tag}: moved and compiles (check the image by hand)"));
        }
        if s1g && (dr.fold_error.is_some() || !dr.post_ok) {
            bad.push(format!("{tag}: S1g case did not converge to a compiling post"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// B-open through macro arguments and pastes: the opening name is an owned argument
/// (refusal), an argument written in a rebuilt body (S1g), or pasted by an owned, a
/// rebuilt or a read-only macro.
#[test]
fn zz_review254c_q3_opening_name_arg_and_paste() {
    // (tag, gen/m.h, dep/m.h, owned macros, opener (a token run before ` { ... }`), expect)
    // expect: "s1g" | "refuse"
    let rows: [(&str, &str, &str, &str, &str, &str); 7] = [
        ("open_arg_two_rebuilt", "#define OPEN2(n) namespace n\n#define OUTER2(n) OPEN2(n)\n", "", "", "OUTER2(legacy)", "refuse"),
        ("open_arg_in_rebuilt_body", "#define GOPEN OPENN(legacy)\n", "", "#define OPENN(n) namespace n\n", "GOPEN", "s1g"),
        ("open_paste_owned", "", "", "#define CAT(a, b) a##b\n", "namespace CAT(leg, acy)", "refuse"),
        ("open_paste_rebuilt", "#define CAT(a, b) a##b\n", "", "", "namespace CAT(leg, acy)", "s1g"),
        ("open_paste_readonly", "", "#define CAT(a, b) a##b\n", "", "namespace CAT(leg, acy)", "refuse"),
        ("open_kw_rebuilt_name_readonly", "#define NSKW namespace\n", "#define DEPNAME legacy\n", "", "NSKW DEPNAME", "refuse"),
        ("open_name_readonly_plain", "", "#define DEPNAME legacy\n", "", "namespace DEPNAME", "refuse"),
    ];
    let mut bad = Vec::new();
    for (tag, gtxt, dep, owned, opener, expect) in rows {
        let mut files: Vec<(&str, String)> = Vec::new();
        let mut inc = String::new();
        if !gtxt.is_empty() {
            files.push(("gen/m.h", format!("#pragma once\n{gtxt}")));
            inc.push_str("#include \"gen/m.h\"\n");
        }
        if !dep.is_empty() {
            files.push(("dep/m.h", format!("#pragma once\n{dep}")));
            inc.push_str("#include \"dep/m.h\"\n");
        }
        let a_h = format!(
            "#pragma once\n{inc}{owned}{opener} {{ inline int h() {{ return 3; }} }}\n\
             namespace legacy {{ inline int mv() {{ return 2; }} }}\n"
        );
        files.push(("a.h", a_h));
        let a = "#include \"a.h\"\nint main() { return $(legacy::h|legacy::h)() + $(legacy::mv|legacy::mv)(); }\n";
        files.push(("a.cpp", a.to_owned()));
        let fv: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let t = format!("zz254c_{tag}");
        let fx = Fixture::try_build(&t, &fv, &one("a.cpp"));
        let d = match fx {
            Ok(fx) => converge_fx(&t, fx, ""),
            Err(e) => {
                eprintln!("ZZ254C {tag}: extract error {e}");
                bad.push(format!("{tag}: extract error {e}"));
                continue;
            }
        };
        eprintln!("ZZ254C FOLD {t}:\n{}", d.summary());
        let r = rs(&d, "legacy::h()");
        let refused = d.rounds.first().is_some_and(|r| !r.is_empty());
        let s1g = r.contains(&StayReason::S1gGenerated);
        eprintln!("ZZ254C {tag}: h {r:?} refused_round1={refused} mv_stays={}", d.stays("legacy::mv()"));
        let ok = match expect {
            "s1g" => s1g && !refused,
            _ => refused && !s1g,
        };
        if !ok {
            bad.push(format!("{tag}: expect {expect}, h {r:?}, rounds {:?}", d.rounds));
        }
        let plain: Vec<(&str, String)> = files
            .iter()
            .map(|(p, t)| {
                (*p, if *p == "a.cpp" { "#include \"a.h\"\nint main() { return legacy::h() + legacy::mv(); }\n".to_owned() } else { t.clone() })
            })
            .collect();
        let pv: Vec<(&str, &str)> = plain.iter().map(|(p, t)| (*p, t.as_str())).collect();
        let lists = if dep.is_empty() { "rebuilt: gen\n" } else { "rebuilt: gen\nreadonly: dep\n" };
        let dr = drv(tag, &pv, lists, &["a.cpp"], &[], None);
        if dr.fold_error.is_none() && dr.accepted == Some(true) && !dr.post_ok {
            bad.push(format!("{tag}: accepted, post does not compile"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// An opening written in a rebuilt FILE whose name is not rebuilt text (an owned macro, a
/// read-only macro): design 254r §1.2 row 3 is a named refusal (`macro_body`); before
/// this round the unit stayed (`S1g`, the opening's expansion file).
#[test]
fn zz_review254c_q3_rebuilt_file_opening_name_from_other_macro() {
    let mut bad = Vec::new();
    for (tag, mac_file, lists) in [
        ("ro_name", "dep/n.h", "rebuilt: gen\nreadonly: dep\n"),
        ("owned_name", "n.h", "rebuilt: gen\n"),
    ] {
        let gtxt = format!("#pragma once\n#include \"{mac_file}\"\nnamespace LNAME {{ int h2(); }}\n");
        let files = [
            (mac_file, "#pragma once\n#define LNAME legacy\n"),
            ("gen/x.h", gtxt.as_str()),
            (
                "a.cpp",
                "#include \"gen/x.h\"\nnamespace legacy { int h2() { return 1; } int mv() { return 2; } }\n\
                 int main() { return $(legacy::h2|legacy::h2)() + $(legacy::mv|legacy::mv)(); }\n",
            ),
        ];
        let t = format!("zz254c_genfile_{tag}");
        let d = conv(&t, &files, &one("a.cpp"), "");
        let r = rs(&d, "legacy::h2()");
        eprintln!("ZZ254C {tag}: h2 {r:?} rounds {:?}", d.rounds);
        let plain = [
            files[0],
            files[1],
            (
                "a.cpp",
                "#include \"gen/x.h\"\nnamespace legacy { int h2() { return 1; } int mv() { return 2; } }\n\
                 int main() { return legacy::h2() + legacy::mv(); }\n",
            ),
        ];
        let dr = drv(&format!("genfile_{tag}"), &plain, lists, &["a.cpp"], &[], None);
        if dr.fold_error.is_some() {
            bad.push(format!("{tag}: the run fails ({:?}) with no refusal or stay", dr.fold_error));
        } else if dr.accepted == Some(true) && !dr.post_ok {
            bad.push(format!("{tag}: accepted, post does not compile"));
        }
        // Also the plan (H-M at the rebuilt opening).
        let p = zz_plan(&d.fx, "a.cpp", &[], &d.out);
        eprintln!("ZZ254C {tag}: plan {p:?}");
        if p.is_err() {
            bad.push(format!("{tag}: plan error {p:?}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// B-qual through other declarator kinds written by a rebuilt macro and expanded in owned
/// code: an out-of-line member function and static data member (the class stays), a
/// class-head, an enum-head, a variable, an explicit specialization of a member template
/// (also of a class template's member template), and the same at TU scope in a rebuilt
/// file.
#[test]
fn zz_review254c_q3_bqual_declarator_kinds() {
    let api = "#pragma once\nnamespace legacy {\n\
               struct S { int m(); static int sm; template <class T> int mt(); };\n\
               template <class T> struct KT { template <class U> int mt() { return 0; } };\n\
               struct X; enum class E : int; extern int v; int mv();\n}\n";
    // (tag, macro body (gen), the entity that must stay S1g)
    let rows: [(&str, &str, &str); 7] = [
        ("ool_member", "int legacy::S::m() { return 1; }", "legacy::S"),
        ("static_member", "int legacy::S::sm = 1;", "legacy::S"),
        ("class_head", "struct legacy::X { int x = 1; };", "legacy::X"),
        ("enum_head", "enum class legacy::E : int { e1 };", "legacy::E"),
        ("variable", "int legacy::v = 1;", "legacy::v"),
        ("member_tmpl_spec", "template <> int legacy::S::mt<int>() { return 1; }", "legacy::S"),
        (
            "class_tmpl_member_tmpl_spec",
            "template <> template <> int legacy::KT<int>::mt<int>() { return 2; }",
            "legacy::KT",
        ),
    ];
    let mut bad = Vec::new();
    for (tag, body, held) in rows {
        for (shape, gtxt, a_mid) in [
            ("macro", format!("#pragma once\n#define GEN_DEF {body}\n"), "#include \"gen/m.h\"\nGEN_DEF\n"),
            ("tu_file", format!("{body}\n"), "#include \"gen/m.h\"\n"),
        ] {
            let a = format!(
                "#include \"api.h\"\n{a_mid}namespace legacy {{ int mv() {{ return 2; }} }}\n\
                 int main() {{ return $(legacy::mv|legacy::mv)(); }}\n"
            );
            let files = [("api.h", api), ("gen/m.h", gtxt.as_str()), ("a.cpp", a.as_str())];
            let t = format!("zz254c_bq_{tag}_{shape}");
            let d = conv(&t, &files, &one("a.cpp"), "");
            let r = rs(&d, held);
            eprintln!("ZZ254C {t}: {held} {r:?}");
            if !r.contains(&StayReason::S1gGenerated) {
                bad.push(format!("{t}: {held} {r:?}"));
            }
            let a = format!(
                "#include \"api.h\"\n{a_mid}namespace legacy {{ int mv() {{ return 2; }} }}\n\
                 int main() {{ return legacy::mv(); }}\n"
            );
            let files = [("api.h", api), ("gen/m.h", gtxt.as_str()), ("a.cpp", a.as_str())];
            let dr = drv(&t, &files, "rebuilt: gen\n", &["a.cpp"], &[], None);
            if dr.fold_error.is_some() || !dr.post_ok {
                bad.push(format!("{t}: real pipeline fold_error={:?} post_ok={}", dr.fold_error, dr.post_ok));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The owned twins of the B-qual kinds (control): everything moves and the post compiles.
#[test]
fn zz_review254c_q3_bqual_owned_control() {
    let api = "#pragma once\nnamespace legacy {\n\
               struct S { int m(); static int sm; template <class T> int mt(); };\n\
               template <class T> struct KT { template <class U> int mt() { return 0; } };\n\
               int mv();\n}\n";
    let a = "#include \"api.h\"\nint legacy::S::m() { return 1; }\nint legacy::S::sm = 1;\n\
             template <> int legacy::S::mt<int>() { return 1; }\n\
             template <> template <> int legacy::KT<int>::mt<int>() { return 2; }\n\
             namespace legacy { int mv() { return 2; } }\n\
             int main() { return legacy::mv(); }\n";
    let files = [("api.h", api), ("a.cpp", a)];
    let dr = drv("bq_owned_control", &files, "", &["a.cpp"], &[], None);
    assert!(dr.fold_error.is_none() && dr.post_ok, "{dr:?}");
}

/// Namespace aliases: the qualifier of a declarator is an alias (owned alias with a
/// rebuilt definition, rebuilt alias with an owned definition), and an alias-declaration
/// / namespace alias in a macro-spelled rebuilt root.
#[test]
fn zz_review254c_q3_alias_shapes() {
    let mut bad = Vec::new();
    for (tag, files, lists) in [
        (
            "alias_owned_def_rebuilt",
            vec![
                ("api.h", "#pragma once\nnamespace legacy { int q(); int mv(); }\nnamespace L = legacy;\n"),
                ("gen/q.inc", "int L::q() { return 1; }\n"),
                ("a.cpp", "#include \"api.h\"\n#include \"gen/q.inc\"\nnamespace legacy { int mv() { return 2; } }\nint main() { return legacy::q() + legacy::mv(); }\n"),
            ],
            "rebuilt: gen\n",
        ),
        (
            "alias_rebuilt_def_owned",
            vec![
                ("api.h", "#pragma once\nnamespace legacy { int q(); int mv(); }\n"),
                ("gen/al.h", "#pragma once\n#include \"api.h\"\nnamespace L = legacy;\n"),
                ("a.cpp", "#include \"gen/al.h\"\nint L::q() { return 1; }\nnamespace legacy { int mv() { return 2; } }\nint main() { return legacy::q() + legacy::mv(); }\n"),
            ],
            "rebuilt: gen\n",
        ),
        (
            "alias_macro_qualified_def",
            vec![
                ("api.h", "#pragma once\nnamespace legacy { int q(); int mv(); }\nnamespace L = legacy;\n"),
                ("gen/m.h", "#pragma once\n#define DEF_Q int L::q() { return 1; }\n"),
                ("a.cpp", "#include \"api.h\"\n#include \"gen/m.h\"\nDEF_Q\nnamespace legacy { int mv() { return 2; } }\nint main() { return legacy::q() + legacy::mv(); }\n"),
            ],
            "rebuilt: gen\n",
        ),
        (
            "alias_decls_in_macro_root",
            vec![
                ("gen/m.h", "#pragma once\n#define LEGACY_NAME legacy\n"),
                ("a.h", "#pragma once\n#include \"gen/m.h\"\nnamespace LEGACY_NAME { using A = int; template <class T> using AT = T; namespace LI = ::legacy; struct T1 { int t = 1; }; }\nnamespace legacy { inline int mv() { A a = 1; AT<int> b = 1; return a + b + T1{}.t; } }\n"),
                ("a.cpp", "#include \"a.h\"\nint main() { return legacy::mv(); }\n"),
            ],
            "rebuilt: gen\n",
        ),
    ] {
        let dr = drv(tag, &files, lists, &["a.cpp"], &[], None);
        if dr.fold_error.is_none() && dr.accepted == Some(true) && !dr.post_ok {
            bad.push(format!("{tag}: accepted, post does not compile"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// The alias-declaration root through the fold and verify (test renderer).
#[test]
fn zz_review254c_q3_alias_decls_in_macro_root_verify() {
    let files = [
        ("gen/m.h", "#pragma once\n#define LEGACY_NAME legacy\n"),
        (
            "a.h",
            "#pragma once\n#include \"gen/m.h\"\nnamespace LEGACY_NAME { using A = int; template <class T> using AT = T; namespace LI = ::legacy; struct T1 { int t = 1; }; }\n\
             namespace legacy { inline int mv() { $(A|legacy::A) a = 1; $(AT|legacy::AT)<int> b = 1; return a + b + $(T1|legacy::T1){}.t; } }\n",
        ),
        ("a.cpp", "#include \"a.h\"\nint main() { return $(legacy::mv|legacy::mv)(); }\n"),
    ];
    let obs = one("a.cpp");
    let d = conv("zz254c_alias_root", &files, &obs, "");
    eprintln!("ZZ254C alias root kept {}", d.out.stay_set.kept.len());
    let (verdict, posts) = zz_images("zz254c_alias_root", &d, &obs);
    zz_assert_verified("zz254c_alias_root", &verdict, &posts, &d);
}

/// Two-component `--from` (`a::legacy`): one binding token rebuilt, one owned. Design
/// 254r §1.2: any rebuilt binding token holds (`S1g`).
#[test]
fn zz_review254c_q3_two_component_from_mixed_binding() {
    let rule = MigrateRule::parse("a::legacy", "acme").unwrap();
    let mut bad = Vec::new();
    for (tag, gtxt, a_h) in [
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
    ] {
        let files = [
            ("gen/m.h", gtxt),
            ("a.h", a_h),
            ("a.cpp", "#include \"a.h\"\nint main() { return $(a::legacy::g|a::legacy::g)() + $(a::legacy::mv|a::legacy::mv)(); }\n"),
        ];
        let t = format!("zz254c_two_{tag}");
        match conv_rule(&t, &rule, &files, &one("a.cpp")) {
            Ok(d) => {
                let r = rs(&d, "a::legacy::g()");
                eprintln!("ZZ254C {t}: g {r:?}");
                if !r.contains(&StayReason::S1gGenerated) {
                    bad.push(format!("{t}: g {r:?}"));
                }
            }
            Err(e) => bad.push(format!("{t}: {e}")),
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// A function-template explicit instantiation at TU scope in a rebuilt file, qualified
/// through `--from` (the implementer's "no non-synthetic declaration" note).
#[test]
fn zz_review254c_q7_fn_template_explicit_instantiation() {
    let api = "#pragma once\nnamespace legacy { template <class T> int kf(T) { return 2; } int mv(); }\n";
    let files = [
        ("api.h", api),
        ("gen/inst.inc", "template int legacy::kf<int>(int);\n"),
        (
            "a.cpp",
            "#include \"api.h\"\n#include \"gen/inst.inc\"\nnamespace legacy { int mv() { return 2; } }\n\
             int main() { return legacy::kf(1) + legacy::mv(); }\n",
        ),
    ];
    let dr = drv("fn_inst", &files, "rebuilt: gen\n", &["a.cpp"], &[], None);
    eprintln!("ZZ254C fn_inst closed={}", ok_or_closed(&dr));
    let files_m = [
        ("api.h", api),
        ("gen/inst.inc", "template int legacy::kf<int>(int);\n"),
        (
            "a.cpp",
            "#include \"api.h\"\n#include \"gen/inst.inc\"\nnamespace legacy { int mv() { return 2; } }\n\
             int main() { return $(legacy::kf|legacy::kf)(1) + $(legacy::mv|legacy::mv)(); }\n",
        ),
    ];
    let d = conv("zz254c_fn_inst", &files_m, &one("a.cpp"), "");
    eprintln!("ZZ254C fn_inst kf {:?}", rs(&d, "legacy::kf"));
    assert!(dr.fold_error.is_some() || dr.accepted == Some(false) || dr.post_ok, "accepted with a broken post");
}

// ===================================================================================
// Q4: the implementer's "pre-existing" list. Run here and with the sources of 94cdfc872.

/// Item 3: a `{` from a macro (owned, rebuilt) on a root opening.
#[test]
fn zz_review254c_q4_item3_brace_from_macro() {
    let mut bad = Vec::new();
    for (tag, mac_file, lists) in [("owned", "lb.h", ""), ("rebuilt", "gen/lb.h", "rebuilt: gen\n")] {
        let a_h = format!(
            "#pragma once\n#include \"{mac_file}\"\nnamespace legacy LBRACE inline int k() {{ return 1; }} inline int k2() {{ return 2; }} }}\n"
        );
        let files = [(mac_file, "#pragma once\n#define LBRACE {\n"), ("a.h", a_h.as_str()), ("a.cpp", KW_A_CPP)];
        for (sub, pol) in [("movers", None), ("split", Some("stay legacy::k\n"))] {
            let t = format!("brace_{tag}_{sub}");
            let d = drv(&t, &files, lists, &["a.cpp"], &[], pol);
            if d.fold_error.is_none() && d.accepted == Some(true) && !d.post_ok {
                bad.push(t);
            }
        }
    }
    assert!(bad.is_empty(), "accepted with a broken post: {bad:?}");
}

/// Item 5: a rebuilt-file TU-scope unit (qualified definition, class specialization) under
/// `Derived::Wired`.
#[test]
fn zz_review254c_q4_item5_wired_tu_scope() {
    for (tag, inc) in [
        ("qdef", "int legacy::q() { return 1; }\n"),
        ("spec", "template <> struct legacy::KT<char> { int v() { return 3; } };\n"),
    ] {
        let api = "#pragma once\nnamespace legacy { int q(); template <class T> struct KT { int v() { return 1; } }; int mv(); }\n";
        let files = [
            ("api.h", api),
            ("gen/x.inc", inc),
            (
                "a.cpp",
                "#include \"api.h\"\n#include \"gen/x.inc\"\nnamespace legacy { int mv() { return 2; } }\n\
                 int main() { return $(legacy::q|legacy::q)() + $(legacy::KT|legacy::KT)<char>{}.v() + $(legacy::mv|legacy::mv)(); }\n",
            ),
        ];
        let fx = Fixture::build(&format!("zz254c_wired_{tag}"), &files, &one("a.cpp"));
        let w = zz_fold(&fx, Derived::Wired);
        let u = zz_fold(&fx, Derived::Unwired);
        eprintln!(
            "ZZ254C item5 {tag}: wired={:?} unwired_ok={}",
            w.as_ref().err().map(ToString::to_string),
            u.is_ok()
        );
    }
}

/// Items 1, 2, 4: owned all-stayers shapes (a TU-local using-shadow, a pinned
/// `extern "C"` in an unnamed namespace, `using enum` / `extern "C"` in a pinned block).
#[test]
fn zz_review254c_q4_items_1_2_4_owned_stayers() {
    for (tag, body, policy) in [
        ("i1_tu_local_shadow", "namespace { using ::other::of; }", "stay legacy::*\n"),
        ("i2_unnamed_extern_c", "namespace { extern \"C\" { int kc(); } }", "stay legacy::*\n"),
        ("i4_using_enum", "enum class KE { ka }; using enum KE;", "stay legacy::*\n"),
        ("i4_extern_c", "extern \"C\" { int kc(); }", "stay legacy::*\n"),
    ] {
        let k = format!("#pragma once\n#include \"dep/other.h\"\nnamespace legacy {{ {body} }}\n");
        let files = [
            ("dep/other.h", "#pragma once\nnamespace other { inline int of() { return 0; } }\n"),
            ("gen/none.h", "#pragma once\n"),
            ("k.h", k.as_str()),
            ("a.cpp", "#include \"k.h\"\nnamespace legacy { int mv() { return 5; } }\nint main() { return $(legacy::mv|legacy::mv)(); }\n"),
        ];
        let t = format!("zz254c_{tag}");
        let fx = Fixture::try_build(&t, &files, &one("a.cpp"));
        let Ok(fx) = fx else {
            eprintln!("ZZ254C {tag}: extract error {:?}", fx.err());
            continue;
        };
        let mut opts =
            FoldOptions::new(fx.rule.clone(), fx.ownership.clone(), Wraps::Wired, Derived::Unwired);
        opts.policy = Policy::parse(policy).unwrap();
        match fold(&fx.shards, &fx.store.blobs, &fx.files_map, &mut opts) {
            Err(e) => eprintln!("ZZ254C {tag}: fold error {e}"),
            Ok(out) => {
                let done = Done { fx, out, rounds: vec![vec![]] };
                let (verdict, _posts) = zz_images(&t, &done, &one("a.cpp"));
                eprintln!("ZZ254C {tag}: verdict {verdict} kept={} local_kept={}", done.out.stay_set.kept.len(), done.out.stay_set.local_kept.len());
            }
        }
    }
}

/// Q5 (class B): constructs the owned path handles outside `collect_subtree_units` (its
/// direct-member loop and pass 3b: explicit instantiations / specializations whose rows
/// are not members), in a rebuilt root, through verify (the oracle).
#[test]
fn zz_review254c_q5_rebuilt_root_more_constructs_verify() {
    let mut rows = Vec::new();
    let mut bad = Vec::new();
    for (i, text) in [
        "namespace inner { template <class T> int f(T) { return 0; } } template <> int inner::f<char>(char) { return 1; } template int inner::f<int>(int);",
        "template <class T> int kf(T) { return 0; } template int kf<int>(int); template <> int kf<char>(char) { return 2; }",
        "inline namespace v1 { int iv(); }",
        "namespace kal = ::other;",
        "using A = int; template <class T> using AT = T;",
        "template <class T> struct KS { }; extern template struct KS<int>;",
        "template <class T> struct KP { }; template <class T> struct KP<T*> { }; template <> struct KP<int> { };",
        "template <class T> constexpr int kvt = 1; template <class T> constexpr int kvt<T*> = 2;",
        "struct KF { friend int kfr(KF) { return 0; } friend struct KFF; };",
        "enum KU { ku1, ku2 }; enum class KEC : int;",
    ]
    .iter()
    .enumerate()
    {
        let tag = format!("zz254c_more_{i}");
        let hdr = format!("#pragma once\n#include \"dep/other.h\"\nnamespace legacy {{ {text} }}\n");
        let files: [(&str, &str); 3] = [
            ("dep/other.h", "#pragma once\nnamespace other { inline int o() { return 0; } }\n"),
            ("gen/k.h", &hdr),
            (
                "a.cpp",
                "#include \"gen/k.h\"\nnamespace legacy { int mv() { return 5; } }\n\
                 int main() { return $(legacy::mv|legacy::mv)(); }\n",
            ),
        ];
        let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[])];
        let fx = match zz_fixture(&tag, &files, &obs, &[], &|_| {}) {
            Ok(fx) => fx,
            Err(e) => {
                rows.push(format!("{text:70} extract error {e}"));
                bad.push(tag);
                continue;
            }
        };
        let done = converge_fx(&tag, fx, "");
        let plan = zz_plan(&done.fx, "a.cpp", &[], &done.out);
        let (verdict, _posts) = zz_images(&tag, &done, &obs);
        rows.push(format!(
            "{text:70} mv_moves={} kept={} local_kept={} plan={:?} verdict={verdict}",
            !done.stays("legacy::mv"),
            done.out.stay_set.kept.len(),
            done.out.stay_set.local_kept.len(),
            plan.err()
        ));
        if verify_target() && verdict != "verified" {
            bad.push(tag);
        }
    }
    eprintln!("ZZ254C MORE-CONSTRUCTS\n{}", rows.join("\n"));
    assert!(bad.is_empty(), "{bad:?}\n{}", rows.join("\n"));
}

// ===================================================================================
// Q3 (follow-up): a qualified friend declaration written in a rebuilt file. B-qual
// (design 254r §1.2: "qualified friend") makes `legacy` a binding token of `fr`; it is
// spelled in `gen/`, so `fr` stays S1g. Round b's driver refused it (`stay_not_honoured`).

#[test]
fn zz_review254c_q3_qualified_friend_in_rebuilt_class() {
    let api = "#pragma once\nnamespace legacy { int fr(int); int mv(); }\n";
    let mut bad = Vec::new();
    for (tag, gtxt) in [
        ("tu_class", "#pragma once\n#include \"api.h\"\nstruct G { friend int legacy::fr(int); };\n"),
        ("tu_class_template", "#pragma once\n#include \"api.h\"\ntemplate <class T> struct GT { friend int legacy::fr(int); };\n"),
        ("other_ns_class", "#pragma once\n#include \"api.h\"\nnamespace other { struct G { friend int ::legacy::fr(int); }; }\n"),
    ] {
        let a = "#include \"gen/f.h\"\nnamespace legacy { int fr(int x) { return x; } int mv() { return 2; } }\n\
                 int main() { return $(legacy::fr|legacy::fr)(1) + $(legacy::mv|legacy::mv)(); }\n";
        let files = [("api.h", api), ("gen/f.h", gtxt), ("a.cpp", a)];
        let t = format!("zz254c_friend_{tag}");
        let d = conv(&t, &files, &one("a.cpp"), "");
        let r = rs(&d, "legacy::fr(int)");
        eprintln!("ZZ254C friend {tag}: fr {r:?} rounds {:?}", d.rounds);
        if !r.contains(&StayReason::S1gGenerated) {
            bad.push(format!("{tag}: fr {r:?}"));
        }
        // The verify target's verdict on the rendered image.
        let res = std::panic::catch_unwind(|| run(&t, &files, &one("a.cpp"), ""));
        eprintln!("ZZ254C friend {tag}: run ok={}", res.is_ok());
        if res.is_err() {
            bad.push(format!("{tag}: run (compile/verify) failed"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// A namespace alias that names `--from` itself, declared in a kept unit: a rebuilt
/// root (macro-spelled or file), and the owned control (all pinned). The staying alias
/// still names `legacy`, which still exists; is verify's alias check covered by kept?
#[test]
fn zz_review254c_q3_kept_alias_naming_from() {
    let user = "#include \"a.h\"\nint main() { return $(legacy::mv|legacy::mv)() + $(legacy::LI::st|legacy::st)(); }\n";
    let mut bad = Vec::new();
    for (tag, gtxt, a_h, policy) in [
        (
            "rebuilt_file_root",
            "#pragma once\nnamespace legacy { namespace LI = ::legacy; inline int st() { return 1; } }\n",
            "#pragma once\n#include \"gen/g.h\"\nnamespace legacy { inline int mv() { return 2; } }\n",
            "",
        ),
        (
            "owned_all_pinned",
            "#pragma once\n",
            "#pragma once\n#include \"gen/g.h\"\nnamespace legacy { namespace LI = ::legacy; inline int st() { return 1; } }\n\
             namespace legacy { inline int mv() { return 2; } }\n",
            "stay legacy::LI\nstay legacy::st\n",
        ),
    ] {
        let files = [("gen/g.h", gtxt), ("a.h", a_h), ("a.cpp", user)];
        let t = format!("zz254c_kalias_{tag}");
        let d = conv(&t, &files, &one("a.cpp"), policy);
        eprintln!("ZZ254C kalias {tag}: LI {:?} kept={}", rs(&d, "legacy::LI"), d.out.stay_set.kept.len());
        let res = std::panic::catch_unwind(|| run(&t, &files, &one("a.cpp"), policy));
        eprintln!("ZZ254C kalias {tag}: run ok={}", res.is_ok());
        if res.is_err() {
            bad.push(tag);
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

/// Review-254d probes (local, not for merge).
#[path = "d.rs"]
mod zz_review254d;
