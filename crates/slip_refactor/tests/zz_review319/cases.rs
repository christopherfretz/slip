//! Review-319 probes (not for landing as-is): end-to-end WA hunt over WP-319's
//! using-declaration shadows in definition-time ordinary sets. Each case is
//! converged, planned by the engine, built by Clang 19 pre and post and run, and
//! (verify target) checked by `slip verify`. A case fails only on a wrong
//! answer: an image verify accepts whose build fails or whose exit differs from
//! the pre image's.

use super::*;

fn zz_judge(tag: &str, files: &[(&str, &str)], policy: &str, names: &[&str]) -> Done {
    let obs: Vec<(&str, &[&str])> = vec![("m.cpp", &[][..])];
    let done = converge(tag, files, &obs, policy);
    let e = engine(&done);
    let image = engine_text(&done, "m.cpp");
    let others: Vec<String> = files
        .iter()
        .filter(|(rel, _)| *rel != "m.cpp")
        .map(|(rel, _)| format!("--- {rel}\n{}", engine_text(&done, rel)))
        .collect();
    let (pre, post) = case_exits(&done, &["m.cpp"]);
    let verified = e.verified;
    let rejection =
        e.shared.as_ref().and_then(|s| s.outcome.as_ref()).map(|(o, _)| format!("{o:?}"));
    let stays: Vec<String> = names
        .iter()
        .map(|n| format!("{n}={}{:?}", if done.stays(n) { "STAY" } else { "move" }, done.reasons(n)))
        .collect();
    eprintln!(
        "ZZ319 {tag}: accepted={} edited={} clang_ok={} verified={verified:?} pre={pre:?} post={post:?}\n  stays={stays:?}\n  refusals={:?}\n  verify={rejection:?}\n{}\n--- image m.cpp\n{image}\n{}\n---",
        e.accepted,
        e.edited,
        e.clang_ok,
        e.refusals,
        done.summary(),
        others.join("\n")
    );
    assert!(pre.is_some(), "{tag}: pre image does not build");
    if e.edited && verified == Some(true) {
        assert!(e.clang_ok, "WA {tag}: verify accepts an image clang rejects\n{image}");
        assert_eq!(post, pre, "WA {tag}: verify accepts an image that exits differently\n{image}");
    }
    done
}

const ADL_H: &str = r"
#include <iterator>
#include <utility>
#include <vector>
namespace legacy {
namespace adl_detail {
using std::size;
template <typename R> constexpr auto size_impl(R &&r) -> decltype(size(std::forward<R>(r))) { return size(std::forward<R>(r)); }
inline int helper() { return 0; }
}
template <typename R> constexpr auto adl_size(R &&r) -> decltype(adl_detail::size_impl(std::forward<R>(r))) { return adl_detail::size_impl(std::forward<R>(r)); }
struct Box {};
inline int size(const Box &) { return 7; }
inline int unrelated() { return 0; }
}
int main() {
    std::vector<int> v{1, 2, 3};
    return legacy::adl_size(legacy::Box{}) == 7 && legacy::adl_size(v) == 3 ? legacy::adl_detail::helper() + legacy::unrelated() : 1;
}
";

const ADL_NAMES: &[&str] = &[
    "legacy::adl_detail::size",
    "legacy::adl_detail::size_impl",
    "legacy::adl_detail::helper()",
    "legacy::adl_size",
    "legacy::size(const legacy::Box &)",
    "legacy::unrelated()",
];

/// Q1a: ADL.h with a staying helper in `adl_detail`; `size_impl` and its
/// using-declaration must move together (or stay together).
#[test]
fn zz319_adl_h_staying_helper() {
    zz_judge("zz319_adl_h_staying_helper", &[("m.cpp", ADL_H)], "stay legacy::adl_detail::helper", ADL_NAMES);
}

/// Q1a': ADL.h, `size_impl` pinned: the using-declaration stays with it,
/// `adl_size` moves.
#[test]
fn zz319_adl_h_size_impl_pinned() {
    zz_judge(
        "zz319_adl_h_size_impl_pinned",
        &[("m.cpp", ADL_H)],
        "stay legacy::adl_detail::size_impl",
        ADL_NAMES,
    );
}

/// Q1a'': ADL.h, nothing pinned: everything moves.
#[test]
fn zz319_adl_h_all_move() {
    zz_judge("zz319_adl_h_all_move", &[("m.cpp", ADL_H)], "", ADL_NAMES);
}

/// Q1a''': ADL.h, the ADL target `Box` pinned (its `size` must stay with it).
#[test]
fn zz319_adl_h_box_pinned() {
    zz_judge("zz319_adl_h_box_pinned", &[("m.cpp", ADL_H)], "stay legacy::Box", ADL_NAMES);
}

const SWAP: &str = r"
#include <utility>
namespace legacy {
struct W { int v; };
inline void swap(W &a, W &b) { int t = a.v; a.v = b.v + 100; b.v = t + 100; }
namespace detail {
using std::swap;
template <class T> void do_swap(T &a, T &b) { swap(a, b); }
inline int stays() { return 0; }
}
}
int main() {
    legacy::W a{1}, b{2};
    legacy::detail::do_swap(a, b);
    int x = 1, y = 2;
    legacy::detail::do_swap(x, y);
    return a.v == 102 && b.v == 101 && x == 2 && y == 1 ? legacy::detail::stays() : 1;
}
";

const SWAP_NAMES: &[&str] = &[
    "legacy::detail::swap",
    "legacy::detail::do_swap",
    "legacy::detail::stays()",
    "legacy::W",
    "legacy::swap(legacy::W &, legacy::W &)",
];

/// Q1b: `using std::swap` with a user ADL swap that moves; the helper in
/// `detail` stays.
#[test]
fn zz319_swap_helper_stays() {
    zz_judge("zz319_swap_helper_stays", &[("m.cpp", SWAP)], "stay legacy::detail::stays", SWAP_NAMES);
}

/// Q1b': the dependent caller pinned; W and its swap move.
#[test]
fn zz319_swap_caller_pinned() {
    zz_judge("zz319_swap_caller_pinned", &[("m.cpp", SWAP)], "stay legacy::detail::do_swap", SWAP_NAMES);
}

/// Q1b'': W pinned: its ADL swap stays with it, the caller and the
/// using-declaration may move.
#[test]
fn zz319_swap_w_pinned() {
    zz_judge("zz319_swap_w_pinned", &[("m.cpp", SWAP)], "stay legacy::W", SWAP_NAMES);
}

const FROM_MOVING: &str = r"
namespace legacy {
namespace a { inline int f(int) { return 1; } }
namespace b {
using a::f;
inline int f(long) { return 2; }
template <class T> int g(T t) { return f(t); }
inline int keep() { return 0; }
}
}
int main() { return legacy::b::g(1) == 1 && legacy::b::g(1L) == 2 ? legacy::b::keep() : 1; }
";

const FROM_MOVING_NAMES: &[&str] = &[
    "legacy::a::f(int)",
    "legacy::b::f",
    "legacy::b::f(long)",
    "legacy::b::g",
    "legacy::b::keep()",
];

/// Q1c: a using-declaration of a moving function from another moving
/// namespace; the caller is pinned so the using-declaration stays and must be
/// requalified to the moved target.
#[test]
fn zz319_using_from_moving_ns_caller_pinned() {
    zz_judge(
        "zz319_using_from_moving_ns_caller_pinned",
        &[("m.cpp", FROM_MOVING)],
        "stay legacy::b::g",
        FROM_MOVING_NAMES,
    );
}

/// Q1c': the target pinned; caller and using-declaration move.
#[test]
fn zz319_using_from_moving_ns_target_pinned() {
    zz_judge(
        "zz319_using_from_moving_ns_target_pinned",
        &[("m.cpp", FROM_MOVING)],
        "stay legacy::a::f",
        FROM_MOVING_NAMES,
    );
}

/// Q1c'': a sibling helper in `b` pinned; everything else moves.
#[test]
fn zz319_using_from_moving_ns_keep_pinned() {
    zz_judge(
        "zz319_using_from_moving_ns_keep_pinned",
        &[("m.cpp", FROM_MOVING)],
        "stay legacy::b::keep",
        FROM_MOVING_NAMES,
    );
}

const SPLIT_SET: &str = r"
namespace legacy {
namespace lib {
inline int h(int) { return 1; }
inline int h(long) { return 2; }
}
namespace use {
using lib::h;
template <class T> int g(T t) { return h(t); }
}
}
int main() { return legacy::use::g(1) == 1 && legacy::use::g(1L) == 2 ? 0 : 1; }
";

const SPLIT_NAMES: &[&str] =
    &["legacy::lib::h(int)", "legacy::lib::h(long)", "legacy::use::h", "legacy::use::g"];

/// Q1d: a using-declaration naming an overload set where only one member moves.
#[test]
fn zz319_split_overload_set_one_pinned() {
    zz_judge(
        "zz319_split_overload_set_one_pinned",
        &[("m.cpp", SPLIT_SET)],
        "stay legacy::lib::h(long)",
        SPLIT_NAMES,
    );
}

/// Q1d': the same with the caller pinned.
#[test]
fn zz319_split_overload_set_caller_pinned() {
    zz_judge(
        "zz319_split_overload_set_caller_pinned",
        &[("m.cpp", SPLIT_SET)],
        "stay legacy::use::g\nstay legacy::lib::h(long)",
        SPLIT_NAMES,
    );
}

const BLOCK: &str = r"
namespace legacy {
namespace lib {
inline int h(int) { return 1; }
inline int h(long) { return 2; }
}
template <class T> int g(T t) { using lib::h; return h(t); }
inline int keep() { return 0; }
}
int main() { return legacy::g(1) == 1 && legacy::g(1L) == 2 ? legacy::keep() : 1; }
";

const BLOCK_NAMES: &[&str] =
    &["legacy::lib::h(int)", "legacy::lib::h(long)", "legacy::g", "legacy::keep()"];

/// Q1e: a block-scope using-declaration; the target set stays, the caller moves.
#[test]
fn zz319_block_using_target_pinned() {
    zz_judge("zz319_block_using_target_pinned", &[("m.cpp", BLOCK)], "stay legacy::lib::h", BLOCK_NAMES);
}

/// Q1e': the caller pinned, the target moves.
#[test]
fn zz319_block_using_caller_pinned() {
    zz_judge("zz319_block_using_caller_pinned", &[("m.cpp", BLOCK)], "stay legacy::g", BLOCK_NAMES);
}

const MEMBER: &str = r"
namespace legacy {
struct Base { int f(int) { return 1; } };
inline int f(long) { return 50; }
template <class T> struct D : Base {
    using Base::f;
    int f(long) { return 2; }
    int call(T t) { return f(t); }
};
inline int keep() { return 0; }
}
int main() {
    legacy::D<int> a;
    legacy::D<long> b;
    return a.call(1) == 1 && b.call(1L) == 2 && legacy::f(1L) == 50 ? legacy::keep() : 1;
}
";

const MEMBER_NAMES: &[&str] =
    &["legacy::Base", "legacy::D", "legacy::f(long)", "legacy::keep()"];

/// Q1f: a member using-declaration is not a namespace shadow: pinning the
/// namespace-scope `f(long)` must not drag `D` or `Base`.
#[test]
fn zz319_member_using_ns_function_pinned() {
    zz_judge("zz319_member_using_ns_function_pinned", &[("m.cpp", MEMBER)], "stay legacy::f", MEMBER_NAMES);
}

/// Q1f': `Base` pinned, `D` moves.
#[test]
fn zz319_member_using_base_pinned() {
    zz_judge("zz319_member_using_base_pinned", &[("m.cpp", MEMBER)], "stay legacy::Base", MEMBER_NAMES);
}

const OUTER_USING: &str = r"
namespace legacy {
namespace lib { inline int h(int) { return 1; } }
using lib::h;
namespace detail {
template <class T> int g(T t) { return h(t); }
inline int keep() { return 0; }
}
inline int h(long) { return 2; }
}
int main() { return legacy::detail::g(1) == 1 ? legacy::detail::keep() : 1; }
";

/// Q1g: the using-declaration sits in an enclosing namespace of the caller;
/// the caller is pinned, the target moves.
#[test]
fn zz319_outer_using_caller_pinned() {
    zz_judge(
        "zz319_outer_using_caller_pinned",
        &[("m.cpp", OUTER_USING)],
        "stay legacy::detail::g",
        &["legacy::lib::h(int)", "legacy::h", "legacy::detail::g", "legacy::h(long)"],
    );
}

/// Q1g': the target pinned; the caller moves.
#[test]
fn zz319_outer_using_target_pinned() {
    zz_judge(
        "zz319_outer_using_target_pinned",
        &[("m.cpp", OUTER_USING)],
        "stay legacy::lib::h",
        &["legacy::lib::h(int)", "legacy::h", "legacy::detail::g", "legacy::h(long)"],
    );
}

const TWO_HOLDERS: &str = r"
namespace legacy {
namespace lib { inline int h(int) { return 1; } }
namespace d {
using lib::h;
template <class T> int g1(T t) { return h(t); }
template <class T> int g2(T t) { return h(t) + 1; }
}
}
int main() { return legacy::d::g1(1) == 1 && legacy::d::g2(1) == 2 ? 0 : 1; }
";

/// Q1h: two holders share the using-declaration; one is pinned.
#[test]
fn zz319_two_holders_one_pinned() {
    zz_judge(
        "zz319_two_holders_one_pinned",
        &[("m.cpp", TWO_HOLDERS)],
        "stay legacy::d::g1",
        &["legacy::lib::h(int)", "legacy::d::h", "legacy::d::g1", "legacy::d::g2"],
    );
}

const DEP_USING: &str = r#"
#include "dep/lib.h"
namespace legacy {
namespace detail {
using ::legacy::depns::h;
template <class T> int g(T t) { return h(t); }
inline int keep() { return 0; }
}
}
int main() { return legacy::detail::g(1) == 1 ? legacy::detail::keep() : 1; }
"#;

/// Q1i: the using-declaration names a function a dependency declares under
/// the old root (never moves); the caller and using-declaration move.
#[test]
fn zz319_using_names_dependency_function() {
    zz_judge(
        "zz319_using_names_dependency_function",
        &[("m.cpp", DEP_USING), ("dep/lib.h", "#pragma once\nnamespace legacy::depns { inline int h(int) { return 1; } }\n")],
        "stay legacy::detail::keep",
        &["legacy::detail::h", "legacy::detail::g", "legacy::detail::keep()"],
    );
}

/// Q2 width: the parent namespace is opened before the directive by a nested
/// stayer in this very file; the directive reaches a nested mover only. Keep
/// (main) is right here; the refusal is wider than the gap.
#[test]
fn zz319_directive_parent_opened_by_local_nested_stayer() {
    let src = "namespace legacy::sys { int stays(); }\n\
namespace legacy::sys2 { constexpr int mover() { return 7; } }\n\
using namespace legacy;\n\
static_assert(sys2::mover() == 7);\n\
int main() { return sys2::mover() == 7 ? 0 : 1; }\n";
    zz_judge(
        "zz319_directive_parent_opened_by_local_nested_stayer",
        &[("m.cpp", src)],
        "stay legacy::sys::stays",
        &["legacy::sys::stays()", "legacy::sys2::mover()"],
    );
}

/// Q2 width: the LLVM `.cpp` shape, the parent opened before the directive by
/// a header holding a direct stayer as well as a nested mover.
#[test]
fn zz319_directive_parent_with_direct_stayer_header() {
    let src = "#include \"h.h\"\n\
using namespace legacy;\n\
int main() { return sys::mover() == 7 && stays() == 1 ? 0 : 1; }\n";
    zz_judge(
        "zz319_directive_parent_with_direct_stayer_header",
        &[
            ("m.cpp", src),
            ("h.h", "#pragma once\nnamespace legacy { inline int stays() { return 1; } }\nnamespace legacy::sys { constexpr int mover() { return 7; } }\n"),
        ],
        "stay legacy::stays",
        &["legacy::stays()", "legacy::sys::mover()"],
    );
}

/// Q2/robustness: the refused directive is written by a macro.
#[test]
fn zz319_directive_refusal_in_macro() {
    let src = "#define USE_PARENT using namespace legacy::Parent;\n\
namespace legacy::Parent::Child { constexpr int mover() { return 7; } }\n\
USE_PARENT\n\
using namespace legacy::Parent::Child;\n\
static_assert(Child::mover() == 7);\n\
int main() { return mover() == 7 ? 0 : 1; }\n";
    zz_judge(
        "zz319_directive_refusal_in_macro",
        &[("m.cpp", src)],
        "",
        &["legacy::Parent::Child::mover()"],
    );
}

/// Q2/robustness: the refused directive's whole line comes from a macro
/// defined in a header.
#[test]
fn zz319_directive_refusal_in_header_macro() {
    let src = "#include \"u.h\"\n\
namespace legacy::Parent::Child { constexpr int mover() { return 7; } }\n\
USE_PARENT;\n\
using namespace legacy::Parent::Child;\n\
int main() { return Child::mover() == 7 ? 0 : 1; }\n";
    zz_judge(
        "zz319_directive_refusal_in_header_macro",
        &[("m.cpp", src), ("u.h", "#pragma once\n#define USE_PARENT using namespace legacy::Parent\n")],
        "",
        &["legacy::Parent::Child::mover()"],
    );
}

/// Q1j: the whole ADL.h shape lives in a dependency (old root, never moves);
/// the owned caller moves.
#[test]
fn zz319_adl_h_in_dependency() {
    let dep = "#pragma once\nnamespace legacy {\nnamespace lib { inline int size(int) { return 3; } }\nnamespace adl_detail {\nusing lib::size;\ntemplate <class R> constexpr int size_impl(R r) { return size(r); }\n}\n}\n";
    let src = "#include \"dep/adl.h\"\nnamespace legacy { struct Box {}; inline int size(Box) { return 7; } inline int caller() { return adl_detail::size_impl(Box{}) + adl_detail::size_impl(1); } }\nint main() { return legacy::caller() == 10 ? 0 : 1; }\n";
    zz_judge(
        "zz319_adl_h_in_dependency",
        &[("m.cpp", src), ("dep/adl.h", dep)],
        "",
        &["legacy::caller()", "legacy::Box", "legacy::size(legacy::Box)"],
    );
}

/// Q1k: the using-declaration and the template are in an owned header, the
/// helper that stays is in the header too; two observers.
#[test]
fn zz319_adl_h_header_two_observers() {
    let h = "#pragma once\nnamespace legacy {\nnamespace lib { inline int size(int) { return 3; } }\nnamespace adl_detail {\nusing lib::size;\ntemplate <class R> constexpr int size_impl(R r) { return size(r); }\ninline int helper() { return 0; }\n}\nstruct Box {};\ninline int size(Box) { return 7; }\n}\n";
    let m = "#include \"h.h\"\nint main() { return legacy::adl_detail::size_impl(legacy::Box{}) + legacy::adl_detail::size_impl(1) == 10 ? legacy::adl_detail::helper() : 1; }\n";
    let o = "#include \"h.h\"\nint other() { return legacy::adl_detail::size_impl(2); }\n";
    let obs: Vec<(&str, &[&str])> = vec![("m.cpp", &[][..]), ("o.cpp", &[][..])];
    let done = converge(
        "zz319_adl_h_header_two_observers",
        &[("m.cpp", m), ("o.cpp", o), ("h.h", h)],
        &obs,
        "stay legacy::lib::size",
    );
    let e = engine(&done);
    eprintln!(
        "ZZ319 zz319_adl_h_header_two_observers: accepted={} edited={} clang_ok={} verified={:?} refusals={:?}\n  size={} size_impl={} helper={}\n{}\n--- h.h\n{}",
        e.accepted,
        e.edited,
        e.clang_ok,
        e.verified,
        e.refusals,
        done.stays("legacy::adl_detail::size"),
        done.stays("legacy::adl_detail::size_impl"),
        done.stays("legacy::adl_detail::helper()"),
        done.summary(),
        engine_text(&done, "h.h")
    );
    if e.edited && e.verified == Some(true) {
        assert!(e.clang_ok, "WA: verify accepts an image clang rejects");
    }
}
