//! Round-3 review probes for the paired-route rule (`spec/landed/migrate/WP-406.md`):
//! the alias guard of `writable_nominees` keeps the tie for every alias-spelled
//! nominee piece and still pairs directly named qualified or rooted nominees.

use super::{Done, case_exits, converge, engine, engine_text, one};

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

fn sound(tag: &str, done: &Done, main: &str) {
    let e = engine(done);
    assert_eq!(e.pin_none, 0, "{tag}: pin_none\n{}", done.summary());
    if e.edited && e.clang_ok && e.verified == Some(true) {
        let (pre, post) = case_exits(done, &[main]);
        assert_eq!(pre, post, "{tag}: verify accepts an image that changes the program");
    }
}

const NESTED: &str = "namespace legacy { namespace part {
struct V { int v; };
constexpr bool operator==(V a, unsigned b) { return unsigned(a.v) == b; }
} constexpr int unrelated() { return 42; } }
";
const FITS: &str = "template<class T> constexpr bool fits(T n) { return n == static_cast<unsigned>(n); }
int main() { return fits(3ul) && legacy::unrelated() == 42 ? 0 : 1; }
";

fn run(tag: &str, directive: &str) -> Done {
    let src = format!("{NESTED}{directive}\n{FITS}");
    let done = converge(tag, &[("m.cpp", &src)], &one("m.cpp"), "stay legacy::unrelated");
    report(tag, &done, "m.cpp");
    sound(tag, &done, "m.cpp");
    done
}

/// Directly named nominees (qualified, rooted): the guard must still pair them.
#[test]
fn zz_review167r3_direct_qualified_nominee_still_paired() {
    for (tag, d) in [
        ("zz167r3_direct_qualified", "using namespace legacy::part;"),
        ("zz167r3_direct_rooted_qualified", "using namespace ::legacy::part;"),
    ] {
        let done = run(tag, d);
        assert!(!done.stays("legacy::part::operator=="), "{tag}: {}", done.summary());
    }
}

/// Alias pieces in other positions: an alias declared inside the root namespace
/// (`legacy::P`), an alias of a nested namespace (`LP`), a rooted alias (`::LP`).
#[test]
fn zz_review167r3_other_alias_shapes_keep_the_tie() {
    for (tag, d) in [
        ("zz167r3_alias_inside_root", "namespace legacy { namespace P = part; }\nusing namespace legacy::P;"),
        ("zz167r3_alias_of_nested", "namespace LP = legacy::part;\nusing namespace LP;"),
        ("zz167r3_alias_rooted", "namespace LP = ::legacy::part;\nusing namespace ::LP;"),
        ("zz167r3_alias_of_alias", "namespace L = legacy; namespace LL = L;\nusing namespace LL::part;"),
    ] {
        let done = run(tag, d);
        assert!(done.stays("legacy::part::operator=="), "{tag}: {}", done.summary());
    }
}
