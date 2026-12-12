//! Review probes for the Kiln pin move to 9ab0b8f27 (WP-5163: a plain
//! replacement-list qualifier before a `##` terminal may now be certified).
//! Each case states only soundness: whatever the engine plans, no `pin_none`, and
//! an edited image compiles, exits as the pre image does and (on the verify target)
//! verifies.

use super::{Done, case_exits, converge, engine};

fn assert_sound(tag: &str, done: &Done, mains: &[&str]) {
    let e = engine(done);
    eprintln!(
        "{tag}: accepted={} edited={} clang_ok={} verified={:?} pin_none={} refusals={:?}",
        e.accepted, e.edited, e.clang_ok, e.verified, e.pin_none, e.refusals
    );
    assert_eq!(e.pin_none, 0, "{tag}: pin_none\n{}", done.summary());
    if e.edited {
        assert!(e.clang_ok, "{tag}: edited image does not compile\n{}", done.summary());
        let (pre, post) = case_exits(done, mains);
        assert_eq!(post, pre, "{tag}: exit differs\n{}", done.summary());
        assert_ne!(e.verified, Some(false), "{tag}: verify rejects\n{}", done.summary());
    }
}

const PS: &str = "#pragma once
#define DEFINE_INIT(passName) \\
  int legacy::init##passName##Pass(Registry &r) { return r.n + init##passName##Once(); }
namespace legacy {
struct Registry { int n; };
int initVerPass(Registry &);
int initDomPass(Registry &);
inline int initVerOnce() { return 1; }
inline int initDomOnce() { return 2; }
}
";

const A: &str = "#include \"ps.h\"
using namespace legacy;
DEFINE_INIT(Ver)
DEFINE_INIT(Dom)
int main() { legacy::Registry r{0}; return legacy::initVerPass(r) * 10 + legacy::initDomPass(r) - 12; }
";

/// Both landings of the body's `legacy::` move: the case WP-5163 certifies.
#[test]
fn zz179_paste_qualifier_both_move() {
    let files = [("ps.h", PS), ("a.cpp", A)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..])];
    let done = converge("zz179_both", &files, &obs, "");
    assert_sound("zz179_both", &done, &["a.cpp"]);
}

/// One landing moves, the other stays: the body's `legacy::` cannot be respelled for
/// one expansion alone.
#[test]
fn zz179_paste_qualifier_split_landings() {
    let files = [("ps.h", PS), ("a.cpp", A)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..])];
    let done = converge("zz179_split", &files, &obs, "stay legacy::initDomPass\nstay legacy::initDomOnce");
    assert_sound("zz179_split", &done, &["a.cpp"]);
}
