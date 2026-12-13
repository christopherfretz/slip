//! Round-2 review probes for the paired-route rule (`spec/landed/migrate/WP-406.md`).

use super::{Done, case_exits, converge, engine, engine_text, one, verify_target};

fn report(tag: &str, done: &Done, main: &str) {
    let e = engine(done);
    let (pre, post) = case_exits(done, &[main]);
    eprintln!(
        "ZZ {tag}: accepted={} edited={} clang_ok={} verified={:?} pin_none={} exits {pre:?}->{post:?} refusals={:?}\nstays: {}\nimage:\n{}",
        e.accepted,
        e.edited,
        e.clang_ok,
        e.verified,
        e.pin_none,
        e.refusals,
        done.summary(),
        engine_text(done, main)
    );
}

fn assert_sound(tag: &str, done: &Done, main: &str) {
    let e = engine(done);
    assert_eq!(e.pin_none, 0, "{tag}: pin_none\n{}", done.summary());
    if e.edited && e.clang_ok && e.verified == Some(true) {
        let (pre, post) = case_exits(done, &[main]);
        assert_eq!(pre, post, "{tag}: verify accepts an image that changes the program");
    }
}

/// The shape of `wp406_shared_operator_replay_keeps_the_mixed_hold`, with a
/// dependent named call `emit(out, value)` in place of `out << value` (the new
/// guard covers operator rows only). Either `legacy::emit` stays, or it moves
/// and verify accepts the image (measured: it moves, both images verify).
#[test]
fn zz_review167r2_named_call_replay_keeps_the_mixed_hold() {
    let lib = "#pragma once
namespace legacy {
struct Raw {};
template<class S, class T>
auto emit(S &&, const T &) -> typename T::result { return 7; }
inline int unrelated() { return 42; }
}
namespace printer {
struct Printable { using result = int; };
}
namespace fallback {
struct Value {};
inline int emit(legacy::Raw &, const Value &) { return 3; }
}
";
    let printer = "#pragma once
namespace printer {
template<class T> int print(legacy::Raw &out, const T &value) {
  return emit(out, value);
}
}
";
    let a = "#include \"lib.h\"
namespace { using namespace legacy; }
#include \"printer.h\"
int main() {
  legacy::Raw out;
  return printer::print(out, printer::Printable{}) == 7 ? 0 : 1;
}
";
    let b = "#include \"lib.h\"
#include \"printer.h\"
using namespace legacy;
int main() {
  legacy::Raw out;
  return printer::print(out, fallback::Value{}) == 3 && unrelated() == 42 ? 0 : 1;
}
";
    let tag = "zz167r2_named_replay";
    let done = converge(
        tag,
        &[("lib.h", lib), ("printer.h", printer), ("a.cpp", a), ("b.cpp", b)],
        &[("a.cpp", &[]), ("b.cpp", &[])],
        "stay legacy::Raw",
    );
    report(tag, &done, "a.cpp");
    report(tag, &done, "b.cpp");
    assert_sound(tag, &done, "a.cpp");
    assert_sound(tag, &done, "b.cpp");
    let e = engine(&done);
    if verify_target() {
        assert!(
            done.stays("legacy::emit") || e.verified == Some(true),
            "{tag}: emit moves and verify rejects\n{}",
            done.summary()
        );
    }
}

/// The nominee is a namespace alias written in file text. Soundness only.
#[test]
fn zz_review167r2_alias_nominee_is_sound() {
    let src = "namespace legacy {
struct V { int v; };
constexpr bool operator==(V a, unsigned b) { return unsigned(a.v) == b; }
constexpr int unrelated() { return 42; }
}
namespace L = legacy;
using namespace L;
template<class T> constexpr bool fits(T n) { return n == static_cast<unsigned>(n); }
int main() { return fits(3ul) && unrelated() == 42 ? 0 : 1; }
";
    for (tag, policy) in [("zz167r2_alias_pair", "stay legacy::unrelated"), ("zz167r2_alias_all", "")] {
        let done = converge(tag, &[("m.cpp", src)], &one("m.cpp"), policy);
        report(tag, &done, "m.cpp");
        assert_sound(tag, &done, "m.cpp");
    }
}

/// The nominee's leading `::` comes from a macro (`#define ROOT ::`,
/// `using namespace ROOT legacy;`). The terminal name is file text. Reports the
/// plan; soundness only (the `QualLink::Global` arm of `writable_nominees`).
#[test]
fn zz_review167r2_macro_global_colon_is_sound() {
    let src = "#define ROOT ::
namespace legacy {
struct V { int v; };
constexpr bool operator==(V a, unsigned b) { return unsigned(a.v) == b; }
constexpr int unrelated() { return 42; }
}
using namespace ROOT legacy;
template<class T> constexpr bool fits(T n) { return n == static_cast<unsigned>(n); }
int main() { return fits(3ul) && legacy::unrelated() == 42 ? 0 : 1; }
";
    for (tag, policy) in [("zz167r2_root_pair", "stay legacy::unrelated"), ("zz167r2_root_all", "")] {
        let done = converge(tag, &[("m.cpp", src)], &one("m.cpp"), policy);
        report(tag, &done, "m.cpp");
        assert_sound(tag, &done, "m.cpp");
    }
}
