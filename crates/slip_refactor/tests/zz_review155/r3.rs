//! Review probes for WP-398, third round (zz, not for merge). Each test states
//! the behaviour the review expects or records; a failing test is a finding.

use super::*;

fn report3(tag: &str, done: &Done, files: &[(&str, &str)]) -> String {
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

const R3_R: &str = "#pragma once
#include \"e.h\"
namespace legacy { namespace msgpack {
constexpr endianness Endianness = endianness::big;
struct Reader { const char *Current; template <class T> int readInt(); int read(); };
}}
";
const R3_C: &str = "#include \"r.h\"
using namespace legacy;
template <class T> int h(const char *p) { return (int)support::endian::read<T, endianness::big>(p); }
int k() { return support::endian::other(); }
int user() { char c = 0; return h<char>(&c) + k(); }
";
const R3_M: &str = "int user();\nint main() { return user(); }\n";
const R3_SUPPORT: &str = "namespace support { namespace endian {
template <typename V, endianness E> V read(const void *p) { return *(const V *)p; }
template <typename V> V read(const void *p, endianness) { return *(const V *)p; }
inline int other() { return 0; }
}
inline int s0() { return 0; }
inline int s1() { return 1; }
inline int s2() { return 2; }
}";
const STAY_SUPPORT: &str = "stay legacy::support::endian::read
stay legacy::support::endian::other
stay legacy::support::s0
stay legacy::support::s1
stay legacy::support::s2";

/// e.h with `support` in the same root opening as `endianness` and `extra`
/// unrelated movers (`legacy::u0`.., used nowhere in `r.cpp`).
fn shared_opening(extra: usize) -> String {
    let us: String = (0..extra).map(|i| format!("inline int u{i}() {{ return {i}; }}\n")).collect();
    format!(
        "#pragma once\nnamespace legacy {{\nenum class endianness {{ big, little }};\n{us}{R3_SUPPORT}\n}}\n"
    )
}

/// e.h with `support` in a root opening of its own (same declarations).
fn own_opening(extra: usize) -> String {
    let us: String = (0..extra).map(|i| format!("inline int u{i}() {{ return {i}; }}\n")).collect();
    format!(
        "#pragma once\nnamespace legacy {{\nenum class endianness {{ big, little }};\n{us}}}\nnamespace legacy {{\n{R3_SUPPORT}\n}}\n"
    )
}

/// Records what the image looks like when every member of `legacy::support`
/// stays but its root opening is split (`endianness` moves): the documented
/// cause of the root pin is an empty `support` shell in the movers' part.
#[test]
fn zz155r3_support_stays_root_opening_split() {
    let e = shared_opening(0);
    let files = [("e.h", e.as_str()), ("r.h", R3_R), ("r.cpp", R3_C), ("main.cpp", R3_M)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..]), ("r.cpp", &[][..])];
    let done = converge("zz155r3_shell", &files, &obs, STAY_SUPPORT);
    let s = report3("zz155r3_shell", &done, &files);
    let run = engine(&done);
    assert_eq!(run.pin_none, 0, "{s}");
}

/// The same declarations with `support` opened in a root opening of its own:
/// the refusal pins `support`'s movers only, and staying them alone is the cure (nothing else of the root
/// needs to stay). Shows the ambiguity in the shared-opening case comes from
/// how the split opening is rendered, not from the C++ of the site.
#[test]
fn zz155r3_support_own_opening_cured_by_support_alone() {
    let e = own_opening(3);
    let files = [("e.h", e.as_str()), ("r.h", R3_R), ("r.cpp", R3_C), ("main.cpp", R3_M)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..]), ("r.cpp", &[][..])];
    let done = converge("zz155r3_own", &files, &obs, "stay legacy::support::endian::read");
    let first = report3("zz155r3_own_r1", &done, &files);
    // A root pair pins none of U1's keys (the root's sample): `endianness`, a
    // root mover outside `support`'s root opening, is not pinned. Kills the
    // mutant `if !root` -> `if true || !root` in write_claims_declining.
    let pins = engine(&done).pins.clone();
    assert!(!pins.iter().any(|p| p == "legacy::endianness"), "U1 root key pinned: {first}");
    let done = converge("zz155r3_own_cured", &files, &obs, STAY_SUPPORT);
    let s = report3("zz155r3_own_cured", &done, &files);
    let run = engine(&done);
    assert!(run.accepted && run.clang_ok, "{first}\n{s}");
}

/// Width of the root pin: `support` shares its root opening with `endianness`
/// and three unrelated movers `u0`..`u2` that `r.cpp` never names. Expected
/// (the coordinator's cure): the refusal pins `support`'s movers, not every
/// unit of the root opening. Records the pins.
#[test]
fn zz155r3_root_pin_takes_unrelated_movers() {
    let e = shared_opening(3);
    let files = [("e.h", e.as_str()), ("r.h", R3_R), ("r.cpp", R3_C), ("main.cpp", R3_M)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..]), ("r.cpp", &[][..])];
    let done = converge("zz155r3_wide", &files, &obs, "stay legacy::support::endian::read");
    let s = report3("zz155r3_wide", &done, &files);
    let run = engine(&done);
    assert_eq!(run.pin_none, 0, "{s}");
    assert!(!run.pins.iter().any(|p| p.starts_with("legacy::u")), "unrelated movers pinned: {s}");
}

/// A root pair whose leader namespace has a mover only `main.cpp` declares,
/// with every unit of `r.cpp`'s root openings holding `support` staying, and a
/// directive `using namespace legacy::support;` elsewhere in `r.cpp` (guarded).
/// The root pin has no U1 fallback now: expected no `pin_none`.
#[test]
fn zz155r3_root_pair_mover_elsewhere() {
    let e = shared_opening(0);
    let c = format!(
        "{R3_C}namespace q {{ using namespace legacy::support; inline int z() {{ return s0(); }} }}\n"
    );
    let m =
        format!("{R3_M}namespace legacy {{ namespace support {{ int far() {{ return 0; }} }} }}\n");
    let files =
        [("e.h", e.as_str()), ("r.h", R3_R), ("r.cpp", c.as_str()), ("main.cpp", m.as_str())];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..]), ("r.cpp", &[][..])];
    let policy = format!("{STAY_SUPPORT}\nstay legacy::endianness");
    let done = converge("zz155r3_far", &files, &obs, &policy);
    let s = report3("zz155r3_far", &done, &files);
    let run = engine(&done);
    assert_eq!(run.pin_none, 0, "{s}");
    assert!(!run.accepted || run.clang_ok, "{s}");
}
