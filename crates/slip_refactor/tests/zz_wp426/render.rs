// Review probes for the Rule M macro-opening cuts (attack 1 and 3).
// Each case must either refuse (no edit) or produce an image that clang
// accepts, that `slip verify` accepts (verify target), and that exits as before.

use super::*;

fn no_wrong_answer(tag: &str, done: &Done, mains: &[&str]) {
    let e = engine(done);
    let img = t1_images(done);
    eprintln!(
        "zz {tag}: accepted={} edited={} clang_ok={} verified={:?} refusals={:?} codes={:?} pins={:?}\n{img}",
        e.accepted, e.edited, e.clang_ok, e.verified, e.refusals, e.refusal_codes, e.pins
    );
    if e.accepted && e.edited {
        assert!(e.clang_ok, "{tag}: edited image does not compile\n{img}");
        if verify_target() {
            assert_eq!(e.verified, Some(true), "{tag}: verify\n{img}");
        }
        if !mains.is_empty() {
            let (pre, post) = case_exits(done, mains);
            assert!(pre == post, "{tag}: exit pre={pre:?} post={post:?}\n{img}");
        }
    }
}

const COND_M: &str = "#pragma once\n#ifdef ALT\n#define OPEN namespace legacy { namespace a {\n\
    #else\n#define OPEN namespace legacy { namespace b {\n#endif\n#define CLOSE } }\n";
const COND_BODY: &str = "#pragma once\n#include \"m.h\"\nOPEN\ninline int keep() { return 1; }\n\
    inline int move_me() { return 2; }\nCLOSE\n";

/// Attack 1: the opening macro has a conditional definition; two observers
/// read the same file-text root under different chains (`legacy::a` / `legacy::b`).
#[test]
fn zz_wp426_conditional_definition_mixed() {
    let a = "#include \"body.h\"\nint fa() { return legacy::a::move_me() + legacy::a::keep(); }\n";
    let b = "#include \"body.h\"\nint fb() { return legacy::b::move_me() + legacy::b::keep(); }\n";
    let files = [("m.h", COND_M), ("body.h", COND_BODY), ("a.cpp", a), ("b.cpp", b)];
    let tag = "zz-wp426-cond-mixed";
    let done = converge(
        tag,
        &files,
        &[("a.cpp", &["-DALT"]), ("b.cpp", &[] as &[&str])],
        "stay legacy::a::keep()\nstay legacy::b::keep()\n",
    );
    no_wrong_answer(tag, &done, &[]);
}

#[test]
fn zz_wp426_conditional_definition_all_movers() {
    let a = "#include \"body.h\"\nint fa() { return legacy::a::move_me() + legacy::a::keep(); }\n";
    let b = "#include \"body.h\"\nint fb() { return legacy::b::move_me() + legacy::b::keep(); }\n";
    let files = [("m.h", COND_M), ("body.h", COND_BODY), ("a.cpp", a), ("b.cpp", b)];
    let tag = "zz-wp426-cond-all";
    let done = converge(tag, &files, &[("a.cpp", &["-DALT"]), ("b.cpp", &[] as &[&str])], "");
    no_wrong_answer(tag, &done, &[]);
}

/// Attack 1: #undef and redefinition between two expansions in one file.
#[test]
fn zz_wp426_undef_redefine_between_expansions() {
    const SOURCE: &str = "#define OPEN namespace legacy { namespace a {\n#define CLOSE } }\n\
        OPEN\nint keep_a() { return 1; }\nint move_a() { return 2; }\nCLOSE\n\
        #undef OPEN\n#define OPEN namespace legacy { namespace b {\n\
        OPEN\nint keep_b() { return 3; }\nint move_b() { return 4; }\nCLOSE\n\
        int main() { return $(legacy::a::move_a)() + $(legacy::b::move_b)() \
        - $(legacy::a::keep_a)() - $(legacy::b::keep_b)() - 2; }\n";
    let tag = "zz-wp426-undef-redefine";
    let done = converge(
        tag,
        &[("a.cpp", SOURCE)],
        &one("a.cpp"),
        "stay legacy::a::keep_a()\nstay legacy::b::keep_b()\n",
    );
    no_wrong_answer(tag, &done, &["a.cpp"]);
}

/// Attack 3: the opening macro also delivers a declaration (a stayer) before
/// the first file-text mover.
#[test]
fn zz_wp426_opening_macro_delivers_a_member() {
    const SOURCE: &str = "#define OPEN namespace legacy { namespace d { int from_macro();\n\
        #define CLOSE } }\n\
        OPEN\nint keep() { return 1; }\nint move_me() { return keep(); }\nCLOSE\n\
        int legacy::d::from_macro() { return 5; }\n\
        int main() { return $(legacy::d::move_me)() + $(legacy::d::from_macro)() - 6; }\n";
    let tag = "zz-wp426-open-delivers-member";
    for (pn, policy) in [
        ("keep", "stay legacy::d::keep()\nstay legacy::d::from_macro()\n"),
        ("all", ""),
    ] {
        let tag = format!("{tag}-{pn}");
        let done = converge(&tag, &[("a.cpp", SOURCE)], &one("a.cpp"), policy);
        no_wrong_answer(&tag, &done, &["a.cpp"]);
    }
}

/// Attack 3: the closing macro also delivers a declaration that stays,
/// after the last file-text mover.
#[test]
fn zz_wp426_closing_macro_delivers_a_stayer() {
    const SOURCE: &str = "#define OPEN namespace legacy { namespace d {\n\
        #define CLOSE int tail(); } }\n\
        OPEN\nint keep() { return 1; }\nint move_me() { return keep(); }\nCLOSE\n\
        int legacy::d::tail() { return 5; }\n\
        int main() { return $(legacy::d::move_me)() + $(legacy::d::tail)() - 6; }\n";
    let tag = "zz-wp426-close-delivers-stayer";
    let done = converge(
        tag,
        &[("a.cpp", SOURCE)],
        &one("a.cpp"),
        "stay legacy::d::keep()\nstay legacy::d::tail()\n",
    );
    no_wrong_answer(tag, &done, &["a.cpp"]);
}

/// Attack 1/3: the first mover sits in a conditional group that one observer skips.
#[test]
fn zz_wp426_first_mover_in_conditional_group() {
    let m = "#pragma once\n#define OPEN namespace legacy { namespace d {\n#define CLOSE } }\n";
    let body = "#pragma once\n#include \"m.h\"\nOPEN\ninline int keep() { return 1; }\n\
        #ifdef X\ninline int only_x() { return 2; }\n#endif\n\
        inline int move_me() { return 3; }\nCLOSE\n";
    let a = "#include \"body.h\"\nint fa() { return legacy::d::only_x() + legacy::d::move_me(); }\n";
    let b = "#include \"body.h\"\nint fb() { return legacy::d::keep() + legacy::d::move_me(); }\n";
    let tag = "zz-wp426-cond-group";
    let done = converge(
        tag,
        &[("m.h", m), ("body.h", body), ("a.cpp", a), ("b.cpp", b)],
        &[("a.cpp", &["-DX"]), ("b.cpp", &[] as &[&str])],
        "stay legacy::d::keep()\n",
    );
    no_wrong_answer(tag, &done, &[]);
}

/// Attack 3: a nested file-written namespace holds the first mover, and a
/// stayer follows it in the macro-opened scope.
#[test]
fn zz_wp426_nested_block_first_mover_then_stayer() {
    const SOURCE: &str = "#define OPEN namespace legacy {\n#define CLOSE }\n\
        OPEN\nint keep0() { return 1; }\nnamespace inner { int move_me() { return 2; } }\n\
        int keep1() { return 3; }\nint move2() { return keep1() + inner::move_me(); }\nCLOSE\n\
        int main() { return $(legacy::move2)() + $(legacy::keep0)() - 6; }\n";
    let tag = "zz-wp426-nested-first";
    let done = converge(
        tag,
        &[("a.cpp", SOURCE)],
        &one("a.cpp"),
        "stay legacy::keep0()\nstay legacy::keep1()\n",
    );
    no_wrong_answer(tag, &done, &["a.cpp"]);
}

/// P-name at the leading cut: the reopened nested name is an object-like macro
/// at the cut, so the written `namespace detail {` would expand. The cut must
/// refuse (or the image must still verify).
#[test]
fn zz_wp426_leading_cut_reopened_name_is_a_macro() {
    const SOURCE: &str = "#define OPEN namespace legacy { namespace detail {\n\
        #define CLOSE } }\n\
        OPEN\nint keep() { return 1; }\n#define detail other\nint move_me() { return keep(); }\nCLOSE\n\
        #undef detail\n\
        int main() { return $(legacy::detail::move_me)() - 1; }\n";
    let tag = "zz-wp426-pname-leading";
    let done = converge(tag, &[("a.cpp", SOURCE)], &one("a.cpp"), "stay legacy::detail::keep()\n");
    no_wrong_answer(tag, &done, &["a.cpp"]);
    let e = engine(&done);
    assert!(!(e.accepted && e.edited), "the leading cut must refuse: {:?}", e.refusals);
}

/// P-name at the leading cut: the new root name is a macro in this reading.
#[test]
fn zz_wp426_leading_cut_new_root_is_a_macro() {
    const SOURCE: &str = "#define acme acme_x\n#define OPEN namespace legacy { namespace detail {\n\
        #define CLOSE } }\n\
        OPEN\nint keep() { return 1; }\nint move_me() { return keep(); }\nCLOSE\n\
        int main() { return $(legacy::detail::move_me)() - 1; }\n";
    let tag = "zz-wp426-pname-root";
    let done = converge(tag, &[("a.cpp", SOURCE)], &one("a.cpp"), "stay legacy::detail::keep()\n");
    no_wrong_answer(tag, &done, &["a.cpp"]);
    let e = engine(&done);
    assert!(!(e.accepted && e.edited), "the leading cut must refuse: {:?}", e.refusals);
}
