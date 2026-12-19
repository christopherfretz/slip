//! Review probes for WP-267 (`pair_stubbed`): shapes around the old-root stub.
//! Each probe accepts either a refusal that writes nothing, or an image clang
//! accepts and that exits as its pre image. Each prints its image.

use super::*;

fn zz267_check(tag: &str, files: &[(&str, &str)], policy: &str) -> String {
    let done = converge(tag, files, &[("use.cpp", &[])], policy);
    let e = engine(&done);
    let img = t1_images(&done);
    let report = format!(
        "{tag}: accepted={} edited={} clang_ok={} refusals={:?} codes={:?} pins={:?}\n{img}",
        e.accepted, e.edited, e.clang_ok, e.refusals, e.refusal_codes, e.pins
    );
    eprintln!("ZZ267 {report}");
    if e.edited {
        assert!(e.clang_ok, "clang rejects the image: {report}");
        let (pre, post) = case_exits(&done, &["use.cpp"]);
        assert!(pre.is_some() && pre == post, "exit pre={pre:?} post={post:?}: {report}");
        if verify_target() {
            let outcome = e.shared.as_ref().and_then(|s| s.outcome.as_ref()).map(|(o, _)| o);
            eprintln!("ZZ267 {tag}: verify {outcome:?}");
        }
    } else {
        for (rel, pre, _) in &done.fx.sources {
            assert_eq!(&engine_text(&done, rel), pre, "{rel} written: {report}");
        }
    }
    report
}

/// The nominee is an inline namespace (`legacy::v1`). A stub `namespace legacy {
/// namespace v1 { } }` written before the later `inline namespace v1` opening
/// would make that opening ill-formed ([namespace.def]: `inline` only on a
/// namespace first declared inline). `pair_guarded` refuses this shape.
#[test]
fn zz267_inline_nominee_stub() {
    let kb = "#pragma once
namespace legacy { inline namespace v1 {
struct APInt { int v; };
constexpr bool operator==(unsigned long, const APInt& a) { return a.v == 1; }
} }
";
    let kbtest = "#pragma once
#include \"kb.h\"
namespace {
using namespace legacy::v1;
constexpr bool f(APInt a) { return 1ul == a; }
}
";
    let late = "#pragma once\nnamespace legacy { inline namespace v1 { constexpr int stays() { return 2; } } }\n";
    let source = "#include \"kbtest.h\"
#include \"late.h\"
using namespace legacy::v1;
int main() { return f(APInt{1}) && legacy::stays() == 2 ? 0 : 1; }
";
    let files = [("kb.h", kb), ("kbtest.h", kbtest), ("late.h", late), ("use.cpp", source)];
    zz267_check("zz267_inline", &files, "stay legacy::v1::stays\n");
}

/// As above, but the later opening reopens `v1` without `inline` (allowed). A
/// non-inline stub as `v1`'s first opening makes `v1` non-inline in the image, so
/// `legacy::stays()` no longer finds `legacy::v1::stays`.
#[test]
fn zz267_inline_nominee_stub_plain_reopen() {
    let kb = "#pragma once
namespace legacy { inline namespace v1 {
struct APInt { int v; };
constexpr bool operator==(unsigned long, const APInt& a) { return a.v == 1; }
} }
";
    let kbtest = "#pragma once
#include \"kb.h\"
namespace {
using namespace legacy::v1;
constexpr bool f(APInt a) { return 1ul == a; }
}
";
    let late = "#pragma once\nnamespace legacy { namespace v1 { constexpr int stays() { return 2; } } }\n";
    let source = "#include \"kbtest.h\"
#include \"late.h\"
using namespace legacy::v1;
int main() { return f(APInt{1}) && legacy::stays() == 2 ? 0 : 1; }
";
    let files = [("kb.h", kb), ("kbtest.h", kbtest), ("late.h", late), ("use.cpp", source)];
    zz267_check("zz267_inline_plain", &files, "stay legacy::v1::stays\n");
}

/// The directive's outermost declaration is an inline namespace at file scope:
/// the stub must go before `inline`, not between `inline` and `namespace`.
#[test]
fn zz267_stub_before_inline_outer() {
    let kbtest = "#pragma once
#include \"kb.h\"
inline namespace kbt {
using namespace legacy;
constexpr bool f(APInt a) { return 1ul == a; }
}
";
    let source = "#include \"kbtest.h\"
#include \"late.h\"
using namespace legacy;
int main() { return f(APInt{1}) && legacy::stays() == 2 ? 0 : 1; }
";
    let files =
        [("kb.h", WP267_KB), ("kbtest.h", kbtest), ("late.h", WP267_LATE), ("use.cpp", source)];
    zz267_check("zz267_inline_outer", &files, "stay legacy::stays\n");
}

/// The directive is nested: `namespace outer { namespace { using namespace legacy; } }`.
#[test]
fn zz267_stub_nested_outer() {
    let kbtest = "#pragma once
#include \"kb.h\"
namespace outer { namespace {
using namespace legacy;
constexpr bool f(APInt a) { return 1ul == a; }
} }
";
    let source = "#include \"kbtest.h\"
#include \"late.h\"
using namespace legacy;
int main() { return outer::f(APInt{1}) && legacy::stays() == 2 ? 0 : 1; }
";
    let files =
        [("kb.h", WP267_KB), ("kbtest.h", kbtest), ("late.h", WP267_LATE), ("use.cpp", source)];
    zz267_check("zz267_nested_outer", &files, "stay legacy::stays\n");
}

/// A rooted nomination (`::legacy`) in the unnamed namespace.
#[test]
fn zz267_rooted_nomination() {
    let kbtest = "#pragma once
#include \"kb.h\"
namespace {
using namespace ::legacy;
constexpr bool f(APInt a) { return 1ul == a; }
}
";
    let source = "#include \"kbtest.h\"
#include \"late.h\"
using namespace legacy;
int main() { return f(APInt{1}) && legacy::stays() == 2 ? 0 : 1; }
";
    let files =
        [("kb.h", WP267_KB), ("kbtest.h", kbtest), ("late.h", WP267_LATE), ("use.cpp", source)];
    zz267_check("zz267_rooted", &files, "stay legacy::stays\n");
}

/// The attack: a member of the later read-only opening is found through the
/// stubbed directive by a lookup after that opening, inside the unnamed namespace
/// (a second opening of it after `late.h`), while the directive also reaches movers.
#[test]
fn zz267_later_member_found_in_second_unnamed_opening() {
    let kbtest = "#pragma once
#include \"kb.h\"
namespace {
using namespace legacy;
constexpr bool f(APInt a) { return 1ul == a; }
}
";
    let source = "#include \"kbtest.h\"
#include \"late.h\"
namespace { constexpr int g() { return stays(); } }
int main() { return f(APInt{1}) && g() == 2 ? 0 : 1; }
";
    let files =
        [("kb.h", WP267_KB), ("kbtest.h", kbtest), ("late.h", WP267_LATE), ("use.cpp", source)];
    zz267_check("zz267_second_unnamed", &files, "stay legacy::stays\n");
}

/// The attack, overload form: the later read-only opening adds an overload of a
/// moving function's name (`h(long)` stays, `h(int)` moves). A call after it
/// through the directive must keep choosing among both.
#[test]
fn zz267_later_overload_of_a_mover() {
    let kb = "#pragma once
namespace legacy {
struct APInt { int v; };
constexpr bool operator==(unsigned long, const APInt& a) { return a.v == 1; }
constexpr int h(int) { return 1; }
}
";
    let kbtest = "#pragma once
#include \"kb.h\"
namespace {
using namespace legacy;
constexpr bool f(APInt a) { return 1ul == a && h(0) == 1; }
}
";
    let late = "#pragma once\nnamespace legacy { constexpr int h(long) { return 2; } }\n";
    let source = "#include \"kbtest.h\"
#include \"late.h\"
using namespace legacy;
int main() { return f(APInt{1}) && h(0L) == 2 && h(0) == 1 ? 0 : 1; }
";
    let files = [("kb.h", kb), ("kbtest.h", kbtest), ("late.h", late), ("use.cpp", source)];
    zz267_check("zz267_later_overload", &files, "stay legacy::h(long)\n");
}

/// A macro-spelled nomination in the unnamed namespace: the pair cannot be
/// written as text, so the `pair_stubbed` directive must be refused (not kept
/// as written with its old nominee undeclared there).
#[test]
fn zz267_macro_spelled_nomination() {
    let kbtest = "#pragma once
#include \"kb.h\"
#define ZZ_LEGACY legacy
namespace {
using namespace ZZ_LEGACY;
constexpr bool f(APInt a) { return 1ul == a; }
}
";
    let source = "#include \"kbtest.h\"
#include \"late.h\"
using namespace legacy;
int main() { return f(APInt{1}) && legacy::stays() == 2 ? 0 : 1; }
";
    let files =
        [("kb.h", WP267_KB), ("kbtest.h", kbtest), ("late.h", WP267_LATE), ("use.cpp", source)];
    zz267_check("zz267_macro", &files, "stay legacy::stays\n");
}

/// The stubbed header is read by two translation units, one of which reads it
/// before `late.h` and one after: a shared `pair_stubbed` pair.
#[test]
fn zz267_shared_reading() {
    let kbtest = "#pragma once
#include \"kb.h\"
namespace {
using namespace legacy;
constexpr bool f(APInt a) { return 1ul == a; }
}
";
    let source = "#include \"kbtest.h\"
#include \"late.h\"
using namespace legacy;
int main() { return f(APInt{1}) && legacy::stays() == 2 ? 0 : 1; }
";
    let other = "#include \"kbtest.h\"
int other() { return f(APInt{1}) ? 0 : 1; }
";
    let files = [
        ("kb.h", WP267_KB),
        ("kbtest.h", kbtest),
        ("late.h", WP267_LATE),
        ("use.cpp", source),
        ("other.cpp", other),
    ];
    let done = converge("zz267_shared", &files, &[("use.cpp", &[]), ("other.cpp", &[])], "stay legacy::stays\n");
    let e = engine(&done);
    let img = t1_images(&done);
    eprintln!(
        "ZZ267 zz267_shared: accepted={} edited={} clang_ok={} refusals={:?} codes={:?}\n{img}",
        e.accepted, e.edited, e.clang_ok, e.refusals, e.refusal_codes
    );
    if e.edited {
        assert!(e.clang_ok, "clang rejects\n{img}");
    } else {
        for (rel, pre, _) in &done.fx.sources {
            assert_eq!(&engine_text(&done, rel), pre, "{rel} written");
        }
    }
}
