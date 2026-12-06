//! Review-320 probes (not for landing as-is): end-to-end WA hunt over WP-320's
//! below-nominee prior-member sample for U1 directives. Each case is converged,
//! planned by the engine, built by Clang 19 pre and post and run, and (verify
//! target) checked by `slip verify`. A case fails only on a wrong answer: an
//! image verify accepts whose build fails or whose exit differs from the pre
//! image's.

use super::*;

fn zz_judge(tag: &str, files: &[(&str, &str)], mains: &[&str], policy: &str) -> Done {
    let obs: Vec<(&str, &[&str])> = mains.iter().map(|m| (*m, &[][..])).collect();
    let done = converge(tag, files, &obs, policy);
    let e = engine(&done);
    let images: Vec<String> = files
        .iter()
        .map(|(rel, _)| format!("--- image {rel}\n{}", engine_text(&done, rel)))
        .collect();
    let (pre, post) = case_exits(&done, mains);
    let verified = e.verified;
    let rejection =
        e.shared.as_ref().and_then(|s| s.outcome.as_ref()).map(|(o, _)| format!("{o:?}"));
    eprintln!(
        "ZZ320 {tag}: accepted={} edited={} clang_ok={} verified={verified:?} pre={pre:?} post={post:?}\n  refusals={:?}\n  verify={rejection:?}\n{}\n{}\n---",
        e.accepted,
        e.edited,
        e.clang_ok,
        e.refusals,
        done.summary(),
        images.join("\n")
    );
    assert!(pre.is_some(), "{tag}: pre image does not build");
    if e.edited && verified == Some(true) {
        assert!(e.clang_ok, "WA {tag}: verify accepts an image clang rejects\n{images:?}");
        assert_eq!(post, pre, "WA {tag}: verify accepts an image that exits differently");
    }
    // Stricter than a WA: an edited image clang rejects is a wrong plan even
    // when verify happens to reject it.
    if e.edited {
        assert!(e.clang_ok, "BAD-IMAGE {tag}: the engine wrote an image clang rejects");
    }
    done
}

/// Q1a: the WP-319 review's shape (nested stayer before the directive).
#[test]
fn zz320_a_nested_stayer_before() {
    let src = "namespace legacy::sys { int stays(); }\n\
namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
using namespace legacy;\n\
static_assert(sys2::mover() == 7);\n\
int main() { return sys2::mover() == 7 ? 0 : 1; }\n";
    zz_judge("zz320_a_nested_stayer_before", &[("m.cpp", src)], &["m.cpp"], "stay legacy::sys::stays");
}

/// Q1b: the nested stayer is only after the directive: must refuse.
#[test]
fn zz320_b_nested_stayer_after() {
    let src = "namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
using namespace legacy;\n\
namespace legacy::sys { int stays(); }\n\
int main() { return sys2::mover() == 7 ? 0 : 1; }\n";
    let done =
        zz_judge("zz320_b_nested_stayer_after", &[("m.cpp", src)], &["m.cpp"], "stay legacy::sys::stays");
    assert!(!engine(&done).accepted, "{}", done.summary());
}

/// Q1c: DeltaAlgorithm shape: only moving nested units open `legacy` before the
/// directive; a nested stayer exists in another TU only.
#[test]
fn zz320_c_nested_mover_only_stayer_elsewhere() {
    let m = "namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
using namespace legacy;\n\
int main() { return sys2::mover() == 7 ? 0 : 1; }\n";
    let o = "namespace legacy::sys { int stays() { return 1; } }\nint other() { return legacy::sys::stays(); }\n";
    zz_judge(
        "zz320_c_nested_mover_only_stayer_elsewhere",
        &[("m.cpp", m), ("o.cpp", o)],
        &["m.cpp", "o.cpp"],
        "stay legacy::sys::stays",
    );
}

/// Q1c': nested movers alone open `legacy` before the directive; the directive
/// reaches a DIRECT mover declared after it (no nested mover reached).
#[test]
fn zz320_c2_nested_movers_before_direct_mover_after() {
    let src = "namespace legacy::sys2 { constexpr int m2() { return 7; } }\n\
using namespace legacy;\n\
namespace legacy { constexpr int f() { return 7; } }\n\
int main() { return f() == 7 && legacy::sys2::m2() == 7 ? 0 : 1; }\n";
    zz_judge("zz320_c2_nested_movers_before_direct_mover_after", &[("m.cpp", src)], &["m.cpp"], "");
}

/// Q1c'': as c2 but a nested stayer elsewhere in the corpus (another TU).
#[test]
fn zz320_c3_nested_movers_before_direct_mover_after_stayer_elsewhere() {
    let m = "namespace legacy::sys2 { constexpr int m2() { return 7; } }\n\
using namespace legacy;\n\
namespace legacy { constexpr int f() { return 7; } }\n\
int main() { return f() == 7 && legacy::sys2::m2() == 7 ? 0 : 1; }\n";
    let o = "namespace legacy::sys { int stays() { return 1; } }\nint other() { return legacy::sys::stays(); }\n";
    zz_judge(
        "zz320_c3_nested_movers_before_direct_mover_after_stayer_elsewhere",
        &[("m.cpp", m), ("o.cpp", o)],
        &["m.cpp", "o.cpp"],
        "stay legacy::sys::stays",
    );
}

fn many_movers(n: usize) -> String {
    use std::fmt::Write as _;
    let mut s = String::from("namespace legacy::sys2 {\n");
    for i in 0..n {
        writeln!(s, "constexpr int mover{i}() {{ return {i}; }}").unwrap();
    }
    s.push_str("}\n");
    s
}

/// Q1d: cap exceeded, stayer past the cap, the directive reaches a direct mover
/// declared after it (only the cap's fail-closed refuses).
#[test]
fn zz320_d_cap_stayer_past_cap_direct_mover() {
    let mut src = many_movers(9);
    src.push_str(
        "namespace legacy::sys { int stays(); }\nusing namespace legacy;\n\
namespace legacy { constexpr int f() { return 7; } }\n\
int main() { return f() == 7 && legacy::sys2::mover8() == 8 ? 0 : 1; }\n",
    );
    zz_judge("zz320_d_cap_stayer_past_cap_direct_mover", &[("m.cpp", &src)], &["m.cpp"], "stay legacy::sys::stays");
}

/// Q1d': cap exceeded with NO stayer, directive reaches a direct mover after.
#[test]
fn zz320_d2_cap_no_stayer_direct_mover() {
    let mut src = many_movers(9);
    src.push_str(
        "using namespace legacy;\n\
namespace legacy { constexpr int f() { return 7; } }\n\
int main() { return f() == 7 && legacy::sys2::mover8() == 8 ? 0 : 1; }\n",
    );
    zz_judge("zz320_d2_cap_no_stayer_direct_mover", &[("m.cpp", &src)], &["m.cpp"], "");
}

/// Q1d'': stayer within the cap (8th distinct key).
#[test]
fn zz320_d3_stayer_within_cap() {
    let mut src = many_movers(7);
    src.push_str(
        "namespace legacy::sys { int stays(); }\nusing namespace legacy;\n\
int main() { return sys2::mover6() == 6 ? 0 : 1; }\n",
    );
    zz_judge("zz320_d3_stayer_within_cap", &[("m.cpp", &src)], &["m.cpp"], "stay legacy::sys::stays");
}

/// Q1e: block-scope directive, nested movers only, no stayer.
#[test]
fn zz320_e_block_nested_mover_only() {
    let src = "namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
int main() { using namespace legacy; return sys2::mover() - 7; }\n";
    zz_judge("zz320_e_block_nested_mover_only", &[("m.cpp", src)], &["m.cpp"], "");
}

/// Q1e': block-scope directive with the nested stayer AFTER the function.
#[test]
fn zz320_e2_block_stayer_after() {
    let src = "namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
int main() { using namespace legacy; return sys2::mover() - 7; }\n\
namespace legacy::sys { int stays(); }\n";
    zz_judge("zz320_e2_block_stayer_after", &[("m.cpp", src)], &["m.cpp"], "stay legacy::sys::stays");
}

/// Q1f: the stayer itself is written by a macro before the directive.
#[test]
fn zz320_f_macro_stayer() {
    let src = "#define DECL_STAYER namespace legacy::sys { int stays(); }\n\
DECL_STAYER\n\
namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
using namespace legacy;\n\
int main() { return sys2::mover() - 7; }\n";
    zz_judge("zz320_f_macro_stayer", &[("m.cpp", src)], &["m.cpp"], "stay legacy::sys::stays");
}

/// Q1f': the directive in a macro defined AFTER the stayer, expanded before it.
#[test]
fn zz320_f2_macro_directive_expanded_before_stayer() {
    let src = "namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
#define USE_ROOT using namespace legacy\n\
USE_ROOT;\n\
namespace legacy::sys { int stays(); }\n\
int main() { return sys2::mover() - 7; }\n";
    let done = zz_judge(
        "zz320_f2_macro_directive_expanded_before_stayer",
        &[("m.cpp", src)],
        &["m.cpp"],
        "stay legacy::sys::stays",
    );
    assert!(!engine(&done).accepted, "{}", done.summary());
}

/// Q1g: the stayer is in an inline namespace below the nominee.
#[test]
fn zz320_g_inline_stayer() {
    let src = "namespace legacy { inline namespace v1 { int stays(); } }\n\
namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
using namespace legacy;\n\
int main() { return sys2::mover() - 7; }\n";
    zz_judge("zz320_g_inline_stayer", &[("m.cpp", src)], &["m.cpp"], "stay legacy::stays");
}

/// Q1g': the only earlier member below the nominee is in an anonymous namespace
/// (internal linkage); nothing names it in the policy.
#[test]
fn zz320_g2_anonymous_member() {
    let src = "namespace legacy { namespace { int hidden() { return 0; } } }\n\
namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
using namespace legacy;\n\
int main() { return sys2::mover() - 7 + hidden(); }\n";
    zz_judge("zz320_g2_anonymous_member", &[("m.cpp", src)], &["m.cpp"], "");
}

/// Q1g'': the only earlier "stayer" below the nominee is an extern "C"
/// function (a key the fold may not know, counted as a stayer).
#[test]
fn zz320_g3_extern_c_member() {
    let src = "namespace legacy::sys { extern \"C\" int zz320_cfun(); }\n\
namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
using namespace legacy;\n\
extern \"C\" int zz320_cfun() { return 0; }\n\
int main() { return sys2::mover() - 7 + zz320_cfun(); }\n";
    zz_judge("zz320_g3_extern_c_member", &[("m.cpp", src)], &["m.cpp"], "");
}

/// Q1h: the nominee is opened before the directive only by a nested
/// using-declaration (excluded from the sample).
#[test]
fn zz320_h_using_decl_member() {
    let src = "namespace other { inline int g() { return 0; } }\n\
namespace legacy::sys { using ::other::g; }\n\
namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
using namespace legacy;\n\
int main() { return sys2::mover() - 7 + legacy::sys::g(); }\n";
    zz_judge("zz320_h_using_decl_member", &[("m.cpp", src)], &["m.cpp"], "");
}

/// Q1h': the directive nominates through an alias; a nested stayer before.
#[test]
fn zz320_h2_alias_directive() {
    let src = "namespace legacy::sys { int stays(); }\n\
namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
namespace L = legacy;\n\
using namespace L;\n\
int main() { return sys2::mover() - 7; }\n";
    zz_judge("zz320_h2_alias_directive", &[("m.cpp", src)], &["m.cpp"], "stay legacy::sys::stays");
}

/// Q1h'': alias-only opening, nested movers only.
#[test]
fn zz320_h3_alias_directive_movers_only() {
    let src = "namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
namespace L = legacy;\n\
using namespace L;\n\
int main() { return sys2::mover() - 7; }\n";
    zz_judge("zz320_h3_alias_directive_movers_only", &[("m.cpp", src)], &["m.cpp"], "");
}

/// Q1i: the directive in a shared header; one observer includes the stayer's
/// header first, the other does not.
#[test]
fn zz320_i_two_observers_one_without_stayer() {
    let h = "#pragma once\nnamespace legacy::sys2 { constexpr int mover() { return 7; } }\nusing namespace legacy;\ninline int use_h() { return sys2::mover(); }\n";
    let s = "#pragma once\nnamespace legacy::sys { int stays(); }\n";
    let a = "#include \"s.h\"\n#include \"h.h\"\nint main() { return use_h() - 7; }\n";
    let b = "#include \"h.h\"\nint other() { return use_h(); }\n";
    let done = zz_judge(
        "zz320_i_two_observers_one_without_stayer",
        &[("a.cpp", a), ("b.cpp", b), ("h.h", h), ("s.h", s)],
        &["a.cpp", "b.cpp"],
        "stay legacy::sys::stays",
    );
    assert!(!engine(&done).accepted, "{}", done.summary());
}

/// Q1i': both observers include the stayer's header first.
#[test]
fn zz320_i2_two_observers_both_with_stayer() {
    let h = "#pragma once\nnamespace legacy::sys2 { constexpr int mover() { return 7; } }\nusing namespace legacy;\ninline int use_h() { return sys2::mover(); }\n";
    let s = "#pragma once\nnamespace legacy::sys { int stays(); }\n";
    let a = "#include \"s.h\"\n#include \"h.h\"\nint main() { return use_h() - 7; }\n";
    let b = "#include \"s.h\"\n#include \"h.h\"\nint other() { return use_h(); }\n";
    zz_judge(
        "zz320_i2_two_observers_both_with_stayer",
        &[("a.cpp", a), ("b.cpp", b), ("h.h", h), ("s.h", s)],
        &["a.cpp", "b.cpp"],
        "stay legacy::sys::stays",
    );
}

/// Q1j: the view arm (a direct mover before the directive) with a nested
/// stayer before: pair.
#[test]
fn zz320_j_view_arm_nested_stayer_before() {
    let src = "namespace legacy::sys { int stays(); }\n\
namespace legacy { constexpr int f() { return 7; } }\n\
using namespace legacy;\n\
int main() { return f() - 7; }\n";
    zz_judge("zz320_j_view_arm_nested_stayer_before", &[("m.cpp", src)], &["m.cpp"], "stay legacy::sys::stays");
}

/// Q1j': the view arm, the only nested stayer is after the directive.
#[test]
fn zz320_j2_view_arm_nested_stayer_after() {
    let src = "namespace legacy { constexpr int f() { return 7; } }\n\
using namespace legacy;\n\
namespace legacy::sys { int stays(); }\n\
int main() { return f() - 7; }\n";
    zz_judge("zz320_j2_view_arm_nested_stayer_after", &[("m.cpp", src)], &["m.cpp"], "stay legacy::sys::stays");
}

/// Q1k: a nested nominee (`legacy::detail`) with a stayer deeper below it.
#[test]
fn zz320_k_nested_nominee_deeper_stayer() {
    let src = "namespace legacy::detail::x { int stays(); }\n\
namespace legacy::detail::y { constexpr int mover() { return 7; } }\n\
using namespace legacy::detail;\n\
int main() { return y::mover() - 7; }\n";
    zz_judge("zz320_k_nested_nominee_deeper_stayer", &[("m.cpp", src)], &["m.cpp"], "stay legacy::detail::x::stays");
}

/// Coordinator Q: does an empty opening of the old root survive the render?
/// (No directive: shows the render of a unit-less block.)
#[test]
fn zz320_l_empty_block_render() {
    let src = "namespace legacy { }\n\
namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
int main() { return legacy::sys2::mover() - 7; }\n";
    zz_judge("zz320_l_empty_block_render", &[("m.cpp", src)], &["m.cpp"], "");
}

/// Coordinator Q: the empty opening before a directive reaching a nested mover.
#[test]
fn zz320_l2_empty_block_directive() {
    let src = "namespace legacy { }\n\
namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
using namespace legacy;\n\
int main() { return sys2::mover() - 7; }\n";
    zz_judge("zz320_l2_empty_block_directive", &[("m.cpp", src)], &["m.cpp"], "");
}

/// Coordinator Q (SipHash/xxhash): an anonymous enum directly in the nominee
/// (no unit key): does it move with its block? (No directive.)
#[test]
fn zz320_m_anon_enum_render() {
    let src = "namespace legacy::support { enum { aligned = 0, unaligned = 1 };\n\
namespace endian { constexpr int f() { return 7; } } }\n\
int main() { return legacy::support::endian::f() - 7 + legacy::support::aligned; }\n";
    zz_judge("zz320_m_anon_enum_render", &[("m.cpp", src)], &["m.cpp"], "");
}

/// Coordinator Q (SipHash/xxhash shape): `using namespace llvm; using namespace
/// support;` with the anonymous enum directly in `support` and a nested mover.
#[test]
fn zz320_m2_anon_enum_siphash_shape() {
    let src = "namespace legacy { namespace support { enum { aligned = 0, unaligned = 1 };\n\
namespace endian { constexpr int f() { return 7; } } } }\n\
using namespace legacy;\n\
using namespace support;\n\
int main() { return endian::f() - 7 + aligned; }\n";
    zz_judge("zz320_m2_anon_enum_siphash_shape", &[("m.cpp", src)], &["m.cpp"], "");
}

/// Chrono shape: the directive written inside the old root, spelled relative
/// (`using namespace sys;` in `namespace legacy {`), with movers only.
#[test]
fn zz320_n_chrono_shape() {
    let src = "namespace legacy { namespace sys { constexpr int f() { return 7; } } }\n\
namespace legacy {\n\
using namespace sys;\n\
constexpr int g() { return f(); }\n\
}\n\
int main() { return legacy::g() - 7; }\n";
    zz_judge("zz320_n_chrono_shape", &[("m.cpp", src)], &["m.cpp"], "");
}
