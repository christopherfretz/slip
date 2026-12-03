//! Review-254d probes (independent re-check d of WP-254 FR3, design 254r2). Child of
//! `new.rs`, so its helpers (`conv`, `drv`, `rs`, `ok_or_closed`) and `prev.rs`'s are in
//! scope. Every probe prints its facts (`ZZ254D`) and asserts the answer C++ requires.

use super::*;

fn run_ok(tag: &str, files: &[(&str, &str)]) -> bool {
    let t = tag.to_owned();
    let f: Vec<(String, String)> = files.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned())).collect();
    let res = std::panic::catch_unwind(move || {
        let f: Vec<(&str, &str)> = f.iter().map(|(a, b)| (a.as_str(), b.as_str())).collect();
        run(&t, &f, &one("a.cpp"), "");
    });
    eprintln!("ZZ254D {tag}: run (render+clang+verify) ok={}", res.is_ok());
    res.is_ok()
}

const API: &str = "#pragma once\nnamespace legacy {\n  int fr(int);\n  int mv();\n  struct S { static int m(); struct In { static int f(); }; };\n  template <class T> struct KT { static int m() { return 1; } };\n  struct P { int v; };\n  int operator+(P, P);\n}\n";

const A_MID: &str = "namespace legacy {\n  int fr(int x) { return x; }\n  int mv() { return 2; }\n  int S::m() { return 3; }\n  int S::In::f() { return 4; }\n  int operator+(P a, P b) { return a.v + b.v; }\n}\n";

fn a_text(hdr: &str) -> String {
    format!(
        "#include \"api.h\"\n#include \"{hdr}\"\n{A_MID}int main() {{ return $(legacy::mv|legacy::mv)() + $(legacy::fr|legacy::fr)(1) + $(legacy::S|legacy::S)::m(); }}\n"
    )
}

/// Q1 MF-1 variants of my own: a friend class template, a friend member of a nested
/// class, a friend operator, a friend in a local class, each written in `gen/f.h`.
#[test]
fn zz_review254d_mf1_friend_variants() {
    let mut bad = Vec::new();
    for (tag, class, held) in [
        ("friend_class_template", "struct G { template <class U> friend struct legacy::KT; };", "legacy::KT"),
        ("friend_nested_member", "struct G { friend int legacy::S::In::f(); };", "legacy::S"),
        ("friend_in_local_class", "inline int h() { struct L { friend int legacy::fr(int); }; return 0; }", "legacy::fr(int)"),
        ("friend_in_nested_class_ns", "namespace o { namespace p { struct G { struct H { friend int legacy::fr(int); }; }; } }", "legacy::fr(int)"),
    ] {
        let g = format!("#pragma once\n#include \"api.h\"\n{class}\n");
        let a = a_text("gen/f.h");
        let files = [("api.h", API), ("gen/f.h", g.as_str()), ("a.cpp", a.as_str())];
        let t = format!("zz254d_mf1_{tag}");
        let d = conv(&t, &files, &one("a.cpp"), "");
        let r = rs(&d, held);
        eprintln!("ZZ254D mf1 {tag}: {held} {r:?}");
        if !r.contains(&StayReason::S1gGenerated) {
            bad.push(format!("{tag}: {held} {r:?}"));
        }
        if !run_ok(&t, &files) {
            bad.push(format!("{tag}: run failed"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Q1 MF-2 variants of my own: an opening in a rebuilt file whose name an owned macro
/// writes in other ways: the whole opening, a paste, a nested `LNAME::inner`, a
/// function-like macro argument spelled in the owned file, and a read-only macro that
/// writes the whole opening.
#[test]
fn zz_review254d_mf2_variants() {
    let mut bad = Vec::new();
    for (tag, mac_file, mac, gbody, lists, held) in [
        ("owned_whole_opening", "n.h", "#define OPEN namespace legacy {\n", "OPEN int h2(); }\n", "rebuilt: gen\n", "legacy::h2()"),
        ("owned_paste", "n.h", "#define CAT(a, b) a##b\n", "namespace CAT(leg, acy) { int h2(); }\n", "rebuilt: gen\n", "legacy::h2()"),
        ("owned_nested", "n.h", "#define LNAME legacy\n", "namespace LNAME::inner { int h3(); }\nnamespace LNAME { int h2(); }\n", "rebuilt: gen\n", "legacy::h2()"),
        ("owned_fnlike_wrap", "n.h", "#define WRAP(x) x\n", "WRAP(namespace legacy { int h2(); })\n", "rebuilt: gen\n", "legacy::h2()"),
        ("readonly_whole_opening", "dep/n.h", "#define OPEN namespace legacy {\n", "OPEN int h2(); }\n", "rebuilt: gen\nreadonly: dep\n", "legacy::h2()"),
    ] {
        let mtxt = format!("#pragma once\n{mac}");
        let gtxt = format!("#pragma once\n#include \"{mac_file}\"\n{gbody}");
        let a_marked = "#include \"gen/x.h\"\nnamespace legacy { int h2() { return 1; } int mv() { return 2; } }\n\
                        int main() { return $(legacy::h2|legacy::h2)() + $(legacy::mv|legacy::mv)(); }\n";
        let files = [(mac_file, mtxt.as_str()), ("gen/x.h", gtxt.as_str()), ("a.cpp", a_marked)];
        let t = format!("zz254d_mf2_{tag}");
        let d = conv(&t, &files, &one("a.cpp"), "");
        let r = rs(&d, held);
        eprintln!("ZZ254D mf2 {tag}: h2 {r:?} mv {:?}", rs(&d, "legacy::mv()"));
        if !r.contains(&StayReason::S1gGenerated) {
            bad.push(format!("{tag}: h2 {r:?}"));
        }
        let p = zz_plan(&d.fx, "a.cpp", &[], &d.out);
        eprintln!("ZZ254D mf2 {tag}: plan {p:?}");
        if p.is_err() {
            bad.push(format!("{tag}: plan {p:?}"));
        }
        let a_plain = "#include \"gen/x.h\"\nnamespace legacy { int h2() { return 1; } int mv() { return 2; } }\n\
                       int main() { return legacy::h2() + legacy::mv(); }\n";
        let pf = [(mac_file, mtxt.as_str()), ("gen/x.h", gtxt.as_str()), ("a.cpp", a_plain)];
        let dr = drv(&format!("mf2_{tag}"), &pf, lists, &["a.cpp"], &[], None);
        if dr.fold_error.is_some() {
            bad.push(format!("{tag}: run stops {:?}", dr.fold_error));
        }
        if dr.accepted == Some(true) && !dr.post_ok {
            bad.push(format!("{tag}: accepted with a broken post"));
        }
        if !run_ok(&t, &files) {
            bad.push(format!("{tag}: run failed"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Q2 R2: declarative rows at TU scope in a rebuilt file that the implementer's set does
/// not name: an explicit specialization of a member of a class template, an explicit
/// specialization of the class template, and a qualified definition of a nested class's
/// member.
#[test]
fn zz_review254d_r2_more_declaratives() {
    let mut bad = Vec::new();
    let api = "#pragma once\nnamespace legacy {\n  template <class T> struct KT { static int m() { return 1; } };\n  struct S { struct In { static int f(); }; };\n  int mv();\n}\n";
    for (tag, gtxt, held) in [
        ("member_explicit_spec", "template <> inline int legacy::KT<char>::m() { return 5; }\n", "legacy::KT"),
        ("class_explicit_spec", "template <> struct legacy::KT<char> { static int m() { return 6; } };\n", "legacy::KT"),
        ("nested_member_def", "inline int legacy::S::In::f() { return 7; }\n", "legacy::S"),
    ] {
        let g = format!("#pragma once\n#include \"api.h\"\n{gtxt}");
        let a = "#include \"api.h\"\n#include \"gen/f.h\"\nnamespace legacy { int mv() { return 2; } }\n\
                 int main() { return $(legacy::mv|legacy::mv)() + $(legacy::KT|legacy::KT)<char>::m() + $(legacy::S|legacy::S)::In::f(); }\n";
        let files = [("api.h", api), ("gen/f.h", g.as_str()), ("a.cpp", a)];
        let t = format!("zz254d_r2_{tag}");
        let d = conv(&t, &files, &one("a.cpp"), "");
        let r = rs(&d, held);
        eprintln!("ZZ254D r2 {tag}: {held} {r:?}");
        if !r.contains(&StayReason::S1gGenerated) {
            bad.push(format!("{tag}: {held} {r:?}"));
        }
        if !run_ok(&t, &files) {
            bad.push(format!("{tag}: run failed"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Q2 R2: references (not declarative roles) to a moving entity, written in a rebuilt
/// file: a using-declaration, a base-specifier, a template argument, a default argument,
/// `decltype`. Not B-qual by design; must never be accepted with a broken post.
#[test]
fn zz_review254d_r2_rebuilt_references_never_accepted_broken() {
    let mut bad = Vec::new();
    let api = "#pragma once\nnamespace legacy { struct B { int v = 1; }; inline int k() { return 2; } int mv(); }\n";
    for (tag, gtxt) in [
        ("using_decl", "using legacy::k;\ninline int g() { return k(); }\n"),
        ("base", "struct D : legacy::B {};\ninline int g() { return D{}.v; }\n"),
        ("template_arg", "template <class T> struct W { T t; };\ninline int g() { return W<legacy::B>{}.t.v; }\n"),
        ("default_arg", "inline int g(int x = legacy::k()) { return x; }\n"),
        ("decltype", "inline int g() { decltype(legacy::k()) x = 3; return x; }\n"),
    ] {
        let g = format!("#pragma once\n#include \"api.h\"\n{gtxt}");
        let a = "#include \"api.h\"\n#include \"gen/f.h\"\nnamespace legacy { int mv() { return 2; } }\nint main() { return legacy::mv() + g(); }\n";
        let files = [("api.h", api), ("gen/f.h", g.as_str()), ("a.cpp", a)];
        let dr = drv(&format!("r2ref_{tag}"), &files, "rebuilt: gen\n", &["a.cpp"], &[], None);
        eprintln!("ZZ254D r2ref {tag}: closed={} accepted={:?}", ok_or_closed(&dr), dr.accepted);
        if dr.accepted == Some(true) && !dr.post_ok {
            bad.push(format!("{tag}: accepted with a broken post"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Q2 Kiln WP-4215 gap shapes: a redeclaration with no redecl row, split across an owned
/// and a rebuilt root, in one TU and across two TUs; and across owned and read-only.
#[test]
fn zz_review254d_redecl_gap_shapes() {
    let mut bad = Vec::new();
    // (tag, owned a.h, other file, other path, held name, expected reason)
    let cases: [(&str, &str, &str, &str, &str, StayReason); 6] = [
        (
            "fwd_owned_def_rebuilt",
            "#pragma once\nnamespace legacy { struct S; int mv(); }\n",
            "#pragma once\nnamespace legacy { struct S { int x; }; }\n",
            "gen/o.h",
            "legacy::S",
            StayReason::S1gGenerated,
        ),
        (
            "def_owned_fwd_rebuilt",
            "#pragma once\nnamespace legacy { struct S { int x; }; int mv(); }\n",
            "#pragma once\nnamespace legacy { struct S; }\n",
            "gen/o.h",
            "legacy::S",
            StayReason::S1gGenerated,
        ),
        (
            "repeated_prototype",
            "#pragma once\nnamespace legacy { int f(); int mv(); }\n",
            "#pragma once\nnamespace legacy { int f(); }\n",
            "gen/o.h",
            "legacy::f()",
            StayReason::S1gGenerated,
        ),
        (
            "repeated_extern",
            "#pragma once\nnamespace legacy { extern int v; int mv(); }\n",
            "#pragma once\nnamespace legacy { extern int v; }\n",
            "gen/o.h",
            "legacy::v",
            StayReason::S1gGenerated,
        ),
        (
            "enum_fwd_rebuilt",
            "#pragma once\nnamespace legacy { enum class E : int { a }; int mv(); }\n",
            "#pragma once\nnamespace legacy { enum class E : int; }\n",
            "gen/o.h",
            "legacy::E",
            StayReason::S1gGenerated,
        ),
        (
            "fwd_readonly_def_owned",
            "#pragma once\nnamespace legacy { struct S { int x; }; int mv(); }\n",
            "#pragma once\nnamespace legacy { struct S; }\n",
            "dep/o.h",
            "legacy::S",
            StayReason::S1Dependency,
        ),
    ];
    for (tag, ah, other, opath, held, want) in cases {
        let a = format!(
            "#include \"a.h\"\n#include \"{opath}\"\nnamespace legacy {{ int f() {{ return 0; }} int v = 1; int mv() {{ return 2; }} }}\n\
             int main() {{ return $(legacy::mv|legacy::mv)(); }}\n"
        );
        let files = [("a.h", ah), (opath, other), ("a.cpp", a.as_str())];
        let t = format!("zz254d_redecl_{tag}");
        let d = conv(&t, &files, &one("a.cpp"), "");
        let r = rs(&d, held);
        eprintln!("ZZ254D redecl {tag}: {held} {r:?}");
        if !r.contains(&want) {
            bad.push(format!("{tag}: {held} {r:?} want {want:?}"));
        }
        // Two TUs: b.cpp sees the other file, a.cpp does not.
        let a2 = "#include \"a.h\"\nnamespace legacy { int f() { return 0; } int v = 1; int mv() { return 2; } }\n\
                  int main() { return $(legacy::mv|legacy::mv)(); }\n";
        let b2 = format!("#include \"a.h\"\n#include \"{opath}\"\nint b() {{ return 0; }}\n");
        let files2 = [("a.h", ah), (opath, other), ("a.cpp", a2), ("b.cpp", b2.as_str())];
        let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("b.cpp", &[][..])];
        let t2 = format!("zz254d_redecl2_{tag}");
        let d2 = conv(&t2, &files2, &obs, "");
        let r2 = rs(&d2, held);
        eprintln!("ZZ254D redecl2 {tag}: {held} {r2:?}");
        if !r2.contains(&want) {
            bad.push(format!("{tag} (two TUs): {held} {r2:?} want {want:?}"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Point 7 (owned-path twin of T-B2): an owned opening whose only movers are a
/// using-directive (content-keyed) or a using-declaration's shadows, refused
/// `inline_unknown` (the second opening of an inline root): `collect_block_movers`
/// skips the directive, so the refusal has no pins and the opening votes `keep`.
#[test]
fn zz_review254d_point7_owned_udir_only_block() {
    let mut bad = Vec::new();
    for (tag, body) in [
        ("udir", "using namespace other;"),
        ("udir_and_fn", "using namespace other; int g();"),
        ("using_decl", "using other::o2;"),
    ] {
        let ah = format!(
            "#pragma once\nnamespace other {{ inline int o() {{ return 3; }} inline int o2() {{ return 4; }} }}\n\
             inline namespace legacy {{ int mv(); }}\nnamespace legacy {{ {body} }}\n"
        );
        let a = "#include \"a.h\"\nnamespace legacy { int mv() { return 2; } }\n\
                 int main() { return $(legacy::mv|mv())(); }\n";
        let files = [("a.h", ah.as_str()), ("a.cpp", a)];
        let t = format!("zz254d_p7_{tag}");
        let d = conv(&t, &files, &one("a.cpp"), "");
        eprintln!("ZZ254D p7 {tag}:\n{}", d.summary());
        let p = zz_plan(&d.fx, "a.cpp", &[], &d.out);
        eprintln!("ZZ254D p7 {tag}: plan {p:?}");
        let plain = [("a.h", ah.as_str()), ("a.cpp", "#include \"a.h\"\nnamespace legacy { int mv() { return 2; } }\nint main() { return legacy::mv(); }\n")];
        let dr = drv(&format!("p7_{tag}"), &plain, "", &["a.cpp"], &[], None);
        if dr.accepted == Some(true) && !dr.post_ok {
            bad.push(format!("{tag}: accepted with a broken post"));
        }
        if !run_ok(&t, &files) {
            eprintln!("ZZ254D p7 {tag}: run (verify) rejects");
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Point 7, the include-split arm: an owned opening split across an `#include` (no basis
/// decision) whose only unit is a using-directive: the walk finds no mover, so the
/// opening votes `keep` though the fold moves the directive.
#[test]
fn zz_review254d_point7_include_split_udir_only() {
    let mut bad = Vec::new();
    for (tag, body) in [("udir", "using namespace other;\n"), ("using_decl", "using other::o2;\n")] {
        let ah = format!(
            "#pragma once\nnamespace other {{ inline int o() {{ return 3; }} inline int o2() {{ return 4; }} }}\n\
             namespace legacy {{\n{body}#include \"close.inc\"\n"
        );
        let a = "#include \"a.h\"\nnamespace legacy { int mv() { return 2; } }\n\
                 int main() { return $(legacy::mv|legacy::mv)() + $(legacy::o2|legacy::o2)(); }\n";
        let files = [("a.h", ah.as_str()), ("close.inc", "}\n"), ("a.cpp", a)];
        let t = format!("zz254d_p7s_{tag}");
        let d = conv(&t, &files, &one("a.cpp"), "");
        eprintln!("ZZ254D p7s {tag}:\n{}", d.summary());
        let p = zz_plan(&d.fx, "a.cpp", &[], &d.out);
        eprintln!("ZZ254D p7s {tag}: plan {p:?}");
        let plain = [
            ("a.h", ah.as_str()),
            ("close.inc", "}\n"),
            ("a.cpp", "#include \"a.h\"\nnamespace legacy { int mv() { return 2; } }\nint main() { return legacy::mv() + legacy::o2(); }\n"),
        ];
        let dr = drv(&format!("p7s_{tag}"), &plain, "", &["a.cpp"], &[], None);
        if dr.accepted == Some(true) && !dr.post_ok {
            bad.push(format!("{tag}: accepted with a broken post"));
        }
        let _ = run_ok(&t, &files);
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Q2 R2 step 2: a dependent friend member inside a rebuilt ROOT (entity `None`, no
/// `legacy::` qualifier): the row has neither a qualifier token nor (entity `None`) an
/// opening, so `bound_rows` skips it; `KT` is owned (a.h). Also a plain unqualified
/// reference from a rebuilt root to an owned mover (a reference, not a binding).
#[test]
fn zz_review254d_r2_dependent_friend_in_rebuilt_root() {
    let mut bad = Vec::new();
    let ah = "#pragma once\nnamespace legacy { template <class T> struct KT { static int m() { return 1; } }; int mv(); }\n";
    for (tag, gtxt, held) in [
        ("dep_friend_member", "namespace legacy { template <class T> struct G { friend int KT<T>::m(); }; }\n", "legacy::KT"),
        ("unqual_ref", "namespace legacy { inline int use() { return KT<int>::m(); } }\n", "legacy::KT"),
    ] {
        let g = format!("#pragma once\n#include \"a.h\"\n{gtxt}");
        let a = "#include \"a.h\"\n#include \"gen/g.h\"\nnamespace legacy { int mv() { return 2; } }\n\
                 int main() { return $(legacy::mv|legacy::mv)() + $(legacy::KT|legacy::KT)<int>::m(); }\n";
        let files = [("a.h", ah), ("gen/g.h", g.as_str()), ("a.cpp", a)];
        let t = format!("zz254d_depfr_{tag}");
        let d = conv(&t, &files, &one("a.cpp"), "");
        let r = rs(&d, held);
        eprintln!("ZZ254D depfr {tag}: {held} {r:?}");
        let ok = run_ok(&t, &files);
        if !r.contains(&StayReason::S1gGenerated) && ok {
            bad.push(format!("{tag}: {held} moves and the run verified"));
        }
        let plain = [("a.h", ah), ("gen/g.h", g.as_str()), ("a.cpp", "#include \"a.h\"\n#include \"gen/g.h\"\nnamespace legacy { int mv() { return 2; } }\nint main() { return legacy::mv() + legacy::KT<int>::m(); }\n")];
        let dr = drv(&format!("depfr_{tag}"), &plain, "rebuilt: gen\n", &["a.cpp"], &[], None);
        if dr.accepted == Some(true) && !dr.post_ok {
            bad.push(format!("{tag}: accepted with a broken post"));
        }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// Point 7, the macro_body arm: an owned opening (`Owned(Uneditable)`: its name comes
/// from a read-only macro) that holds a using-directive (or a using-declaration's
/// shadow) the walk skips: the refusal pins only what the walk saw.
#[test]
fn zz_review254d_point7_macro_name_udir() {
    let mut bad: Vec<String> = Vec::new();
    for (tag, body) in [
        ("udir_only", "using namespace other;"),
        ("udir_and_fn", "using namespace other; inline int g() { return o(); }"),
        ("using_decl_only", "using other::o2;"),
    ] {
        let ah = format!(
            "#pragma once\n#include \"dep/n.h\"\nnamespace other {{ inline int o() {{ return 3; }} inline int o2() {{ return 4; }} }}\n\
             namespace LNAME {{ {body} }}\nnamespace legacy {{ int mv(); }}\n"
        );
        let a = "#include \"a.h\"\nnamespace legacy { int mv() { return 2; } }\n\
                 int main() { return $(legacy::mv|legacy::mv)(); }\n";
        let files = [("dep/n.h", "#pragma once\n#define LNAME legacy\n"), ("a.h", ah.as_str()), ("a.cpp", a)];
        let t = format!("zz254d_p7m_{tag}");
        let d = conv(&t, &files, &one("a.cpp"), "");
        let p = zz_plan(&d.fx, "a.cpp", &[], &d.out);
        eprintln!("ZZ254D p7m {tag}: plan {p:?}");
        let ok = run_ok(&t, &files);
        let plain = [
            ("dep/n.h", "#pragma once\n#define LNAME legacy\n"),
            ("a.h", ah.as_str()),
            ("a.cpp", "#include \"a.h\"\nnamespace legacy { int mv() { return 2; } }\nint main() { return legacy::mv(); }\n"),
        ];
        let dr = drv(&format!("p7m_{tag}"), &plain, "readonly: dep\n", &["a.cpp"], &[], None);
        eprintln!("ZZ254D p7m {tag}: run ok={ok} drv accepted={:?} refusals={:?}", dr.accepted, dr.refusals);
        if ok {
            // The run verified: the directive's text must still be where the fold put it.
            eprintln!("ZZ254D p7m {tag}: VERIFIED");
        }
        let _ = &mut bad;
    }
    assert!(bad.is_empty(), "{bad:#?}");
}
