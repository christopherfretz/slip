//! Review-306 probes (not for landing as-is): end-to-end WA hunt over WP-306's
//! decisions. Each case is converged by the engine, its image built by Clang 19
//! pre and post and run, and (verify target) checked by `slip verify`. A case
//! fails only on a wrong answer: an image verify accepts whose build fails or
//! whose exit differs from the pre image's.

use super::*;

fn zz_judge(tag: &str, files: &[(&str, &str)]) -> (bool, Option<bool>, String) {
    let done = rq_case(tag, files, &["m.cpp"]);
    let e = engine(&done);
    let image = engine_text(&done, "m.cpp");
    let (pre, post) = case_exits(&done, &["m.cpp"]);
    let verified = e.verified;
    let rejection = e.shared.as_ref().and_then(|s| s.outcome.as_ref()).map(|(o, _)| format!("{o:?}"));
    eprintln!(
        "ZZ306 {tag}: accepted={} edited={} clang_ok={} verified={verified:?} pre={pre:?} post={post:?}\n  refusals={:?}\n  verify={rejection:?}\n--- image\n{image}\n---",
        e.accepted, e.edited, e.clang_ok, e.refusals
    );
    assert!(pre.is_some(), "{tag}: pre image does not build");
    if e.edited && verified == Some(true) {
        assert!(e.clang_ok, "WA {tag}: verify accepts an image clang rejects\n{image}");
        assert_eq!(post, pre, "WA {tag}: verify accepts an image that exits differently\n{image}");
    }
    (e.edited, verified, image)
}

/// Q1a: qualified namespace operators redeclared out of line, all owned.
#[test]
fn zz306_ops_owned() {
    let src = r"
namespace legacy {
struct S { int n; };
struct Out { int sum; };
Out &operator<<(Out &, S);
S &operator+=(S &, int);
bool operator==(S, S);
}
legacy::Out &legacy::operator<<(legacy::Out &o, legacy::S s) { o.sum += s.n; return o; }
legacy::S &legacy::operator+=(legacy::S &a, int b) { a.n += b; return a; }
bool legacy::operator==(legacy::S a, legacy::S b) { return a.n == b.n; }
int main() {
    legacy::Out o{0};
    legacy::S a{1};
    a += 4;
    o << a << legacy::S{2};
    return (o.sum == 7 && a == legacy::S{5}) ? 0 : 1;
}
";
    zz_judge("zz306_ops_owned", &[("m.cpp", src)]);
}

/// Q1b: an operator redeclared out of line whose declaration is a read-only
/// dependency's in the old root (stays), next to an owned one that moves.
#[test]
fn zz306_ops_split_dependency() {
    let dep = "namespace legacy { struct D { int n; }; int operator+(D, int); }\n";
    let src = r#"
#include "dep/old.h"
namespace legacy { struct S { int n; }; int operator+(S, int); }
int legacy::operator+(S s, int k) { return s.n + k; }
int legacy::operator+(D d, int k) { return d.n * k; }
int main() { return (legacy::S{1} + 2) + (legacy::D{3} + 4) - 15; }
"#;
    zz_judge("zz306_ops_split_dependency", &[("m.cpp", src), ("dep/old.h", dep)]);
}

/// Q1c: `operator==` redeclared through a namespace alias qualifier and a
/// literal operator.
#[test]
fn zz306_ops_alias_and_literal() {
    let src = r#"
namespace legacy { struct S { int n; }; bool operator==(S, S); int operator""_k(unsigned long long); }
namespace L = legacy;
bool L::operator==(legacy::S a, legacy::S b) { return a.n != b.n; }
int legacy::operator""_k(unsigned long long v) { return int(v) * 3; }
int main() {
    using legacy::operator""_k;
    return (legacy::S{1} == legacy::S{1}) ? 1 : (2_k - 6);
}
"#;
    zz_judge("zz306_ops_alias_and_literal", &[("m.cpp", src)]);
}

/// Q1 / conversion: conversion functions to a moved type, to a stayer type and
/// to a moved alias.
#[test]
fn zz306_conversions() {
    let dep = "namespace legacy { struct Old { int n; }; }\n";
    let src = r#"
#include "dep/old.h"
namespace legacy {
struct New { int n; };
using Alias = New;
struct H { operator Old() const; operator Alias() const; explicit operator int() const; };
}
legacy::H::operator legacy::Old() const { return {7}; }
legacy::H::operator legacy::Alias() const { return {5}; }
legacy::H::operator int() const { return 1; }
int main() {
    legacy::H h;
    legacy::Old o = h;
    legacy::New n = h;
    return o.n + n.n + int(h) - 13;
}
"#;
    zz_judge("zz306_conversions", &[("m.cpp", src), ("dep/old.h", dep)]);
}

/// Q1 / ADL: an operator found only by ADL at instantiation, next to its
/// qualified redeclaration, and a dependency's operator found by ADL too.
#[test]
fn zz306_adl_only_operator() {
    let dep = "namespace legacy { struct Old { int n; }; inline int operator*(Old o, int k) { return o.n * k + 100; } }\n";
    let src = r#"
#include "dep/old.h"
namespace user { template <class T> int twice(T t) { return t * 2; } }
namespace legacy { struct S { int n; }; int operator*(S, int); }
int legacy::operator*(S s, int k) { return s.n * k; }
int operator*(legacy::S, long) { return -50; }
int operator*(legacy::Old, long) { return -50; }
int main() { return user::twice(legacy::S{3}) + user::twice(legacy::Old{1}) - 108; }
"#;
    zz_judge("zz306_adl_only_operator", &[("m.cpp", src), ("dep/old.h", dep)]);
}

/// Q1 / placement: block directive in an out-of-line member, lexical namespace
/// global, holder `legacy`. The dependency's `legacy::pick(int)` is the better
/// overload before; after a move only `inner::pick(long)` is visible unless the
/// call is respelled.
#[test]
fn zz306_block_udir_semantic_scope_overload() {
    let dep = "namespace legacy { inline int pick(int) { return 2; } }\n";
    let src = r#"
#include "dep/pick.h"
namespace legacy { namespace inner { inline int pick(long) { return 1; } } struct W { static int f(); }; }
int legacy::W::f() { using namespace inner; return pick(0); }
int main() { return legacy::W::f() - 2; }
"#;
    zz_judge("zz306_block_udir_semantic_scope_overload", &[("m.cpp", src), ("dep/pick.h", dep)]);
}

/// Q1 / placement: the directive's own target is a read-only dependency's
/// namespace under the old root; the holder moves.
#[test]
fn zz306_block_udir_target_stays() {
    let dep = "namespace legacy { namespace inner { inline int pick(long) { return 1; } } }\n";
    let src = r#"
#include "dep/inner.h"
namespace legacy { struct W { static int f(); }; }
int legacy::W::f() { using namespace inner; return pick(0); }
int main() { return legacy::W::f() - 1; }
"#;
    zz_judge("zz306_block_udir_target_stays", &[("m.cpp", src), ("dep/inner.h", dep)]);
}

/// Q1 / CachePruning: inline-namespace clock and alias under the moving root,
/// reached by a block directive in an out-of-line member.
#[test]
fn zz306_cache_pruning_under_root() {
    let src = r#"
namespace legacy {
namespace chrono_x {
using seconds = long;
inline namespace v1 { struct system_clock { static int now() { return 1; } }; }
}
struct Cache { static int prune(); };
}
int legacy::Cache::prune() {
    using namespace chrono_x;
    return int(seconds(2)) + system_clock::now();
}
int main() { return legacy::Cache::prune() - 3; }
"#;
    zz_judge("zz306_cache_pruning_under_root", &[("m.cpp", src)]);
}

/// Q1 / CachePruning: the clock namespace is a read-only dependency's under the
/// old root (stays), and the holder moves.
#[test]
fn zz306_cache_pruning_dep_clock() {
    let dep = r"
namespace legacy { namespace chrono_x {
using seconds = long;
inline namespace v1 { struct system_clock { static int now() { return 1; } }; }
} }
";
    let src = r#"
#include "dep/clock.h"
namespace legacy { struct Cache { static int prune(); }; }
int legacy::Cache::prune() {
    using namespace chrono_x;
    return int(seconds(2)) + system_clock::now();
}
int main() { return legacy::Cache::prune() - 3; }
"#;
    zz_judge("zz306_cache_pruning_dep_clock", &[("m.cpp", src), ("dep/clock.h", dep)]);
}

/// Q1 / TarWriter: enumerators and a function reached through a block
/// directive whose namespace is a dependency's under the old root.
#[test]
fn zz306_tar_writer_dep_enum() {
    let dep = r"
namespace legacy { namespace sys { namespace fs {
enum CreationDisposition { CD_CreateAlways = 2 };
enum OpenFlags { OF_None = 3 };
inline int open(int s, CreationDisposition d, OpenFlags f) { return s + int(d) + int(f); }
} } }
";
    let src = r#"
#include "dep/fs.h"
namespace legacy { struct TarWriter { static int create(int); }; }
int legacy::TarWriter::create(int s) {
    using namespace sys::fs;
    return open(s, CD_CreateAlways, OF_None);
}
int main() { return legacy::TarWriter::create(4) - 9; }
"#;
    zz_judge("zz306_tar_writer_dep_enum", &[("m.cpp", src), ("dep/fs.h", dep)]);
}

/// Q1 / TarWriter: owned enum reached through a block directive in an
/// out-of-line member defined at global scope. The directive's names appear in
/// the global namespace (Clang: the nearest namespace enclosing the directive
/// lexically and the nominated one). A dependency already declares `acme::OF_None`:
/// after the move, lookup from `acme::TarWriter::create` meets it first.
#[test]
fn zz306_tar_writer_new_root_hides_enumerator() {
    let dep = "namespace acme { const int OF_None = 40; }\n";
    let src = r#"
#include "dep/new.h"
namespace legacy {
namespace sys::fs { enum OpenFlags { OF_None = 3 }; }
struct TarWriter { static int create(); };
}
int legacy::TarWriter::create() {
    using namespace sys::fs;
    return OF_None;
}
int main() { return legacy::TarWriter::create() - 3; }
"#;
    zz_judge("zz306_tar_writer_new_root_hides_enumerator", &[("m.cpp", src), ("dep/new.h", dep)]);
}

/// The same with a function and an outside nominated namespace.
#[test]
fn zz306_new_root_hides_function_through_block_directive() {
    let dep = "namespace acme { inline int name(int) { return 7; } }\nnamespace X { inline int name(long) { return 1; } }\n";
    let src = r#"
#include "dep/new.h"
namespace legacy { struct W { static int f(); }; }
int legacy::W::f() { using namespace X; return name(0); }
int main() { return legacy::W::f() - 1; }
"#;
    zz_judge("zz306_new_root_hides_function_through_block_directive", &[("m.cpp", src), ("dep/new.h", dep)]);
}

/// Shift: a block directive in an out-of-line member at global scope that
/// nominates a stayer namespace under the old root; a moved sibling name in the
/// root competes.
#[test]
fn zz306_block_udir_stayer_target_with_moved_competitor() {
    let dep = "namespace legacy { namespace inner { inline int pick(long) { return 1; } } }\n";
    let src = r#"
#include "dep/inner.h"
namespace legacy { struct W { static int f(); }; inline int pick(int) { return 2; } }
int legacy::W::f() { using namespace ::legacy::inner; return pick(0); }
int main() { return legacy::W::f() - 2; }
"#;
    zz_judge("zz306_block_udir_stayer_target_with_moved_competitor", &[("m.cpp", src), ("dep/inner.h", dep)]);
}

/// Q3: a block directive inside a lambda in an out-of-line definition.
#[test]
fn zz306_lambda_block_directive() {
    let dep = "namespace legacy { namespace inner { inline int pick(long) { return 1; } } }\n";
    let src = r#"
#include "dep/inner.h"
namespace legacy { namespace own { inline int pick(long) { return 5; } } struct W { static int f(); }; }
int legacy::W::f() {
    auto l = [] { using namespace own; return pick(0); };
    auto m = [] { using namespace inner; return pick(0); };
    return l() + m();
}
int main() { return legacy::W::f() - 6; }
"#;
    zz_judge("zz306_lambda_block_directive", &[("m.cpp", src), ("dep/inner.h", dep)]);
}

/// Q3: a block directive in a namespace-scope function whose namespace is
/// nested (lexical `legacy`, holder `legacy::sub`), target found in `sub`.
#[test]
fn zz306_nested_holder_lexical_differs() {
    let dep = "namespace legacy { namespace tools { inline int v() { return 9; } } }\n";
    let src = r#"
#include "dep/tools.h"
namespace legacy {
namespace sub { namespace tools { inline int v() { return 4; } } int f(); }
int sub::f() { using namespace tools; return v(); }
}
int main() { return legacy::sub::f() - 4; }
"#;
    zz_judge("zz306_nested_holder_lexical_differs", &[("m.cpp", src), ("dep/tools.h", dep)]);
}

/// Q2/Q3: member route for a type-valued qualifier whose class stays (dependency)
/// and one that moves.
#[test]
fn zz306_member_route_mixed() {
    let dep = "namespace legacy { struct Old { static constexpr int value = 2; using type = int; }; }\n";
    let src = r#"
#include "dep/old.h"
namespace legacy { struct New { static constexpr int value = 3; using type = long; }; inline New make() { return {}; } inline Old keep() { return {}; } }
int main() {
    legacy::Old::type a = decltype(legacy::keep())::value;
    legacy::New::type b = decltype(legacy::make())::value;
    return int(a + b) - 5;
}
"#;
    zz_judge("zz306_member_route_mixed", &[("m.cpp", src), ("dep/old.h", dep)]);
}

/// Control for the hiding probes: the same names without a block directive
/// (namespace-scope directive, and an in-namespace function body), to tell a
/// WP-306 placement defect from an older collision gap.
#[test]
fn zz306_control_new_root_hides_namespace_scope() {
    let dep = "namespace acme { const int OF_None = 40; inline int name(int) { return 7; } }\nnamespace X { inline int name(long) { return 1; } }\n";
    let src = r#"
#include "dep/new.h"
namespace legacy {
namespace sys::fs { enum OpenFlags { OF_None = 3 }; }
struct T { static int c(); };
int g() { using namespace X; return name(0); }
int T::c() { using namespace sys::fs; return OF_None; }
}
int main() { return legacy::T::c() + legacy::g() - 4; }
"#;
    zz_judge("zz306_control_new_root_hides_namespace_scope", &[("m.cpp", src), ("dep/new.h", dep)]);
}

/// Control: block directive in an in-namespace member whose target stays.
#[test]
fn zz306_control_target_stays_in_namespace_body() {
    let dep = "namespace legacy { namespace inner { inline int pick(long) { return 1; } } }\n";
    let src = r#"
#include "dep/inner.h"
namespace legacy { struct W { static int f(); }; int W::f() { using namespace inner; return pick(0); } }
int main() { return legacy::W::f() - 1; }
"#;
    zz_judge("zz306_control_target_stays_in_namespace_body", &[("m.cpp", src), ("dep/inner.h", dep)]);
}
