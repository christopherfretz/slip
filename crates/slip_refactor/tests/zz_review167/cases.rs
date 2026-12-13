//! Review probes for the paired-route rule (`spec/landed/migrate/WP-406.md`).

use super::{Done, case_exits, converge, engine, engine_text, one};
use slip_model::migrate::StayReason;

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

/// Never a wrong image: no pin_none, and an image verify accepts runs as the pre image.
fn assert_sound(tag: &str, done: &Done, main: &str) {
    let e = engine(done);
    assert_eq!(e.pin_none, 0, "{tag}: pin_none\n{}", done.summary());
    if e.edited && e.clang_ok && e.verified == Some(true) {
        let (pre, post) = case_exits(done, &[main]);
        assert_eq!(pre, post, "{tag}: verify accepts an image that changes the program:\n{}", engine_text(done, main));
    }
}

const MACRO_NS: &str = "#define NS legacy
namespace legacy {
struct V { int v; };
constexpr bool operator==(V a, unsigned b) { return unsigned(a.v) == b; }
constexpr int unrelated() { return 42; }
}
using namespace NS;
template <class T> static constexpr bool fits(T n) { return n == static_cast<unsigned>(n); }
static_assert(fits(3ul));
int main() { return fits(3ul) && unrelated() == 42 ? 0 : 1; }
";

/// The directive's nominee is spelled through a macro (`using namespace NS;`). Only
/// the `using` keyword is file text, so the rule counts the route as paired, but the
/// plan neither pairs nor retargets the directive (U1 cannot write either edit into
/// the macro-spelled nominee): with a stayer the image keeps `using namespace NS;`
/// alone and verify rejects it; with nothing staying the image keeps it naming a
/// namespace that no longer exists and clang rejects it. A directive the plan does not
/// pair must keep the tie, as the macro-written and macro-argument cases of
/// `wp406_unpaired_directives_keep_the_tie` do.
#[test]
fn zz_review167_macro_spelled_nominee_keeps_the_tie() {
    for (tag, policy) in [("zz167_macro_ns_pair", "stay legacy::unrelated"), ("zz167_macro_ns_all", "")] {
        let done = converge(tag, &[("m.cpp", MACRO_NS)], &one("m.cpp"), policy);
        report(tag, &done, "m.cpp");
        assert_sound(tag, &done, "m.cpp");
        assert_eq!(done.reasons("legacy::operator=="), [StayReason::S6Pin], "{tag}: {}", done.summary());
    }
}

/// Pre-existing (U1, not the paired-route rule): a macro-spelled directive that reaches
/// nothing (every use is qualified) while everything moves. The plan accepts an image
/// that keeps `using namespace NS;` naming a namespace that no longer exists, and
/// clang rejects it; U1 should refuse (with a pin) or keep a `legacy` declaration.
#[test]
fn zz_review167_macro_spelled_nominee_unused_all_move() {
    let src = "#define NS legacy
namespace legacy { constexpr int f() { return 1; } }
using namespace NS;
int main() { return legacy::f() - 1; }
";
    let tag = "zz167_macro_ns_unused";
    let done = converge(tag, &[("m.cpp", src)], &one("m.cpp"), "");
    report(tag, &done, "m.cpp");
    assert_sound(tag, &done, "m.cpp");
    let e = engine(&done);
    assert!(!e.edited || e.clang_ok, "{tag}: the image does not compile:\n{}", engine_text(&done, "m.cpp"));
}

/// The only `legacy` block before the directive holds a stayer; the mover is declared in
/// a later block, after the directive and before the template. The pair names `::acme`
/// before any `acme` block exists.
#[test]
fn zz_review167_mover_declared_after_the_directive() {
    let src = "namespace legacy { constexpr int unrelated() { return 42; } }
using namespace legacy;
namespace legacy {
struct V { int v; };
constexpr bool operator==(V a, unsigned b) { return unsigned(a.v) == b; }
}
template <class T> static constexpr bool fits(T n) { return n == static_cast<unsigned>(n); }
static_assert(fits(3ul));
int main() { return fits(3ul) && unrelated() == 42 ? 0 : 1; }
";
    let tag = "zz167_mover_after_directive";
    let done = converge(tag, &[("m.cpp", src)], &one("m.cpp"), "stay legacy::unrelated");
    report(tag, &done, "m.cpp");
    assert_sound(tag, &done, "m.cpp");
}
