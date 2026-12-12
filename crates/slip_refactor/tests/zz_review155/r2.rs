//! Review probes for WP-398, second round (zz, not for merge). Each test states
//! the behaviour the review expects; a failing test is a finding.

use super::*;

fn report2(tag: &str, done: &Done, files: &[(&str, &str)]) -> String {
    let run = engine(done);
    let mut s = format!(
        "ZZ {tag}: accepted={} edited={} clang_ok={} pin_none={} verified={:?} refusals={:?} subjects={:?} pins={:?}\n{}",
        run.accepted,
        run.edited,
        run.clang_ok,
        run.pin_none,
        run.verified,
        run.refusals,
        run.refusal_subjects,
        run.pins,
        done.summary()
    );
    for (rel, _) in files {
        s.push_str(&format!("--- {rel}\n{}\n", engine_text(done, rel)));
    }
    eprintln!("{s}");
    s
}

const R2_E: &str = "#pragma once
namespace legacy {
enum class endianness { big, little };
namespace support { namespace endian {
template <typename V, endianness E> V read(const void *p) { return *(const V *)p; }
template <typename V> V read(const void *p, endianness) { return *(const V *)p; }
inline int other() { return 0; }
}
inline int s0() { return 0; }
inline int s1() { return 1; }
inline int s2() { return 2; }
}}
";
const R2_R: &str = "#pragma once
#include \"e.h\"
namespace legacy { namespace msgpack {
constexpr endianness Endianness = endianness::big;
struct Reader { const char *Current; template <class T> int readInt(); int read(); };
}}
";
const R2_C: &str = "#include \"r.h\"
using namespace legacy;
using namespace legacy::support;
using namespace msgpack;
template <class T> int Reader::readInt() { return (int)endian::read<T, Endianness>(Current); }
int Reader::read() { return readInt<char>() + endian::other() + s0() + (int)endian::read<char, Endianness>(Current); }
";
const R2_M: &str = "#include \"r.h\"
int main() { char c = 0; legacy::msgpack::Reader r{&c}; return r.read(); }
";

/// The paired nominee's pins (`Pins::paired_units`) stay every mover the unit
/// declares in `legacy::support` (here `s0`..`s2` beside `endian`). Staying
/// only `endian`'s mover (`other`) already makes `endian` name one namespace:
/// no `mason::support::endian` exists, so `endian::read` as written finds only
/// `legacy::support::endian` even with the directive paired. Observational:
/// the narrower cure is refused (P0 needs the whole nominee), so the
/// nominee-wide pin is the cure P0 accepts; it must still pin, never nothing.
#[test]
fn zz155r2_endian_mover_alone_cures() {
    let files = [("e.h", R2_E), ("r.h", R2_R), ("r.cpp", R2_C), ("main.cpp", R2_M)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..]), ("r.cpp", &[][..])];
    let base = "stay legacy::support::endian::read\nstay legacy::msgpack::Reader";
    let done = converge("zz155r2_nominee_pins", &files, &obs, base);
    let first = report2("zz155r2_nominee_pins", &done, &files);
    let policy = format!("{base}\nstay legacy::support::endian::other");
    let done = converge("zz155r2_endian_only", &files, &obs, &policy);
    let s = report2("zz155r2_endian_only", &done, &files);
    let run = engine(&done);
    // Observed: still refused (P0 needs the whole nominee, not only `endian`),
    // pinning the nominee's other movers: no pin_none.
    assert_eq!(run.pin_none, 0, "{first}\n{s}");
    assert!(run.accepted || !run.pins.is_empty(), "{first}\n{s}");
}

/// The ir-small `clang_rejected` class (`YAMLRemarkParser.cpp:63`): a stayer
/// of `legacy::remarks` read through the leader `remarks` in `a.cpp`, whose
/// only mover (`only`) is declared in `b.cpp`. `using namespace legacy;` is
/// paired (`top` moves), `using namespace legacy::remarks;` gets a guard
/// (`namespace mason { namespace remarks { } }`), and `remarks::Magic` as
/// written then finds two namespaces. Expected: the engine never accepts a set
/// clang rejects (spelled, or refused with a pin).
#[test]
fn zz155r2_guard_namespace_makes_leader_ambiguous() {
    let h = "#pragma once
namespace legacy { namespace remarks { constexpr int Magic = 1; } }
namespace legacy { int top(); }
";
    let a = "#include \"h.h\"
using namespace legacy;
using namespace legacy::remarks;
int f() { return remarks::Magic + top(); }
";
    let b = "#include \"h.h\"
namespace legacy { namespace remarks { int only() { return 1; } } int top() { return remarks::only(); } }
int f();
int main() { return f() - 2; }
";
    let files = [("h.h", h), ("a.cpp", a), ("b.cpp", b)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("b.cpp", &[][..])];
    let done = converge("zz155r2_guard_leader", &files, &obs, "stay legacy::remarks::Magic");
    let s = report2("zz155r2_guard_leader", &done, &files);
    let run = engine(&done);
    assert!(!run.accepted || run.clang_ok, "{s}");
}

/// The dependent call's leader found through the ROOT's directive: a function
/// template at global scope (`h<T>`, `support::endian::read<T, E>`), so
/// `support` is found only through `using namespace legacy;`, which U1 pairs.
/// `read` stays and `other` moves. `nominee_units_of` gives the root no units
/// (staying them all keeps the root whole). Expected: no `pin_none`, and a pin
/// set narrower than every mover of `legacy` in the unit; records the pins.
#[test]
fn zz155r2_dependent_call_through_root_directive() {
    let c = "#include \"r.h\"
using namespace legacy;
template <class T> int h(const char *p) { return (int)support::endian::read<T, endianness::big>(p); }
int k() { return support::endian::other(); }
int user() { char c = 0; return h<char>(&c) + k(); }
";
    let m = "int user();\nint main() { return user(); }\n";
    let files = [("e.h", R2_E), ("r.h", R2_R), ("r.cpp", c), ("main.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..]), ("r.cpp", &[][..])];
    let done = converge("zz155r2_root_pins", &files, &obs, "stay legacy::support::endian::read");
    let first = report2("zz155r2_root_pins", &done, &files);
    let run = engine(&done);
    assert_eq!(run.pin_none, 0, "{first}");
    assert!(!run.pins.iter().any(|p| p.contains("msgpack")), "root movers pinned: {first}");
    // Follow the pins round by round, as the corpus loop does: the pinned set
    // must converge to an accepted plan without pin_none.
    let mut policy = "stay legacy::support::endian::read".to_owned();
    let mut pins = run.pins.clone();
    let mut log = String::new();
    for round in 2..=6 {
        for p in &pins {
            policy.push_str(&format!("\nstay {}", p.trim_end_matches("()")));
        }
        let tag = format!("zz155r2_root_round{round}");
        let done = converge(&tag, &files, &obs, &policy);
        let run = engine(&done);
        log.push_str(&format!(
            "round {round}: accepted={} clang_ok={} pin_none={} refusals={:?} pins={:?}\n",
            run.accepted, run.clang_ok, run.pin_none, run.refusals, run.pins
        ));
        if run.accepted || run.pin_none != 0 || run.pins.is_empty() {
            eprintln!("ZZ rounds\n{log}--- r.cpp\n{}", engine_text(&done, "r.cpp"));
            assert!(run.accepted && run.clang_ok && run.pin_none == 0, "{log}");
            return;
        }
        pins = run.pins.clone();
    }
    panic!("no convergence in 6 rounds:\n{log}");
}
