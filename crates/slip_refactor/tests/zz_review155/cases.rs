//! Review probes for WP-398 (an argument-dependent route read from its
//! bringers). Each test states the behaviour the review expects; a failing
//! test is a finding.

use super::*;

fn report(tag: &str, done: &Done, files: &[(&str, &str)]) -> String {
    let run = engine(done);
    let mut s = format!(
        "ZZ {tag}: accepted={} edited={} clang_ok={} pin_none={} verified={:?} refusals={:?} subjects={:?}\n{}",
        run.accepted,
        run.edited,
        run.clang_ok,
        run.pin_none,
        run.verified,
        run.refusals,
        run.refusal_subjects,
        done.summary()
    );
    for (rel, _) in files {
        if !rel.starts_with("dep/") {
            s.push_str(&format!("--- {rel}\n{}\n", engine_text(done, rel)));
        }
    }
    eprintln!("{s}");
    s
}

/// A pasted call (class X) in a staying function of `legacy`, found by ordinary
/// lookup and by argument-dependent lookup through two bringers: `R` (read-only,
/// stays) and `S` (owned, moves). The lookup hold needs one bringer and holds
/// through `R`; P0 now needs each, so the route through `S` is dead, P0 proposes
/// the direct spelling, the pasted name refuses it (`crossing`), and the refusal
/// pins only the holder and the found declaration (`holder_and_found`): neither
/// cures it. Expected: no `pin_none` (the site is kept, or refused with a pin
/// that cures it, e.g. `S`).
const ZZ_H: &str = "#pragma once
namespace legacy { struct R {}; template <class A, class B> int fun(A &, B &) { return 1; } }
#define CALL(x, a, b) f##x(a, b)
";
const ZZ_A_PASTED: &str = "#include \"dep/h.h\"
namespace legacy { struct S {}; int g() { R r; S s; return CALL(un, r, s); } }
";
const ZZ_A_WRITTEN: &str = "#include \"dep/h.h\"
namespace legacy { struct S {}; int g() { R r; S s; return fun(r, s); } }
";
const ZZ_M: &str = "namespace legacy { int g(); }\nint main() { return legacy::g() - 1; }\n";

#[test]
fn zz155_pasted_call_second_bringer_moves_no_pin_none() {
    let files = [("dep/h.h", ZZ_H), ("a.cpp", ZZ_A_PASTED), ("m.cpp", ZZ_M)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..])];
    let done = converge("zz155_pasted_bringers", &files, &obs, "stay legacy::g");
    let s = report("zz155_pasted_bringers", &done, &files);
    let run = engine(&done);
    assert_eq!(run.pin_none, 0, "{s}");
    // Round 2: refused with a pin on the moving bringer is a cure too.
    assert!((run.accepted && run.clang_ok) || run.refusal_subjects == ["legacy::S"], "{s}");
}

/// The same call written in text (observed only: base keeps it, head spells it).
#[test]
fn zz155_written_call_second_bringer_moves() {
    let files = [("dep/h.h", ZZ_H), ("a.cpp", ZZ_A_WRITTEN), ("m.cpp", ZZ_M)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..])];
    let done = converge("zz155_written_bringers", &files, &obs, "stay legacy::g");
    let s = report("zz155_written_bringers", &done, &files);
    let run = engine(&done);
    assert!(run.accepted && run.clang_ok, "{s}");
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{s}");
    }
}

/// A bringer with no namespace-scope carrier of its own: the closure type of a
/// lambda written at namespace scope (an alias's `decltype` and a variable's
/// initializer). Expected: the call is kept or spelled, never refused whole
/// (`pin_none`); records whether an unseen bringer arises from a parsed shape
/// (the WP doc says none does).
const ZZ_L_H: &str = "#pragma once
namespace legacy {
template <class F> int call(F f) { return f(1); }
using L = decltype([](int v) { return v; });
inline auto lam = [](int v) { return v + 1; };
}
";
const ZZ_L_A: &str = "#include \"h.h\"
namespace legacy { int g() { return call(L{}) + call(lam); } }
using namespace legacy;
int h() { return call(L{}) + call(lam); }
";
const ZZ_L_M: &str =
    "namespace legacy { int g(); }\nint h();\nint main() { return legacy::g() + h() - 6; }\n";

#[test]
fn zz155_namespace_scope_closure_bringer() {
    let files = [("h.h", ZZ_L_H), ("a.cpp", ZZ_L_A), ("m.cpp", ZZ_L_M)];
    let obs: Vec<(&str, &[&str])> = vec![("a.cpp", &[][..]), ("m.cpp", &[][..])];
    for (tag, policy) in [
        ("zz155_closure_all_move", ""),
        ("zz155_closure_call_stays", "stay legacy::call"),
        ("zz155_closure_g_stays", "stay legacy::g\nstay legacy::call"),
    ] {
        let done = converge(tag, &files, &obs, policy);
        let s = report(tag, &done, &files);
        let run = engine(&done);
        assert_eq!(run.pin_none, 0, "{s}");
        assert!(run.accepted && run.clang_ok, "{s}");
    }
}

/// `MsgPackReader.cpp`'s shape (the package's own fixture) with the whole of
/// `endian` staying: the `read` templates do not move, so the dependent call
/// needs no spelling. Records whether a pin on `read` cures the site (a narrow
/// refusal exists) or the plan is still refused.
const ZZ_E: &str = "#pragma once
namespace legacy {
enum class endianness { big, little };
namespace support { namespace endian {
template <typename V, endianness E> V read(const void *p) { return *(const V *)p; }
template <typename V> V read(const void *p, endianness) { return *(const V *)p; }
inline int other() { return 0; }
}}}
";
const ZZ_R: &str = "#pragma once
#include \"e.h\"
namespace legacy { namespace msgpack {
constexpr endianness Endianness = endianness::big;
struct Reader { const char *Current; template <class T> int readInt(); int read(); };
}}
";
const ZZ_C: &str = "#include \"r.h\"
using namespace legacy;
using namespace legacy::support;
using namespace msgpack;
template <class T> int Reader::readInt() { return (int)endian::read<T, Endianness>(Current); }
int Reader::read() { return readInt<char>() + endian::other() + (int)endian::read<char, Endianness>(Current); }
";
const ZZ_MM: &str = "#include \"r.h\"
int main() { char c = 0; legacy::msgpack::Reader r{&c}; return r.read(); }
";

#[test]
fn zz155_msgpack_endian_stays_whole() {
    let files = [("e.h", ZZ_E), ("r.h", ZZ_R), ("r.cpp", ZZ_C), ("main.cpp", ZZ_MM)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..]), ("r.cpp", &[][..])];
    for (tag, policy) in [
        ("zz155_msgpack_other", "stay legacy::support::endian::other"),
        (
            "zz155_msgpack_endian_all",
            "stay legacy::support::endian::other\nstay legacy::support::endian::read",
        ),
        ("zz155_msgpack_endian_glob", "stay legacy::support::endian::*"),
    ] {
        let done = converge(tag, &files, &obs, policy);
        let s = report(tag, &done, &files);
        let run = engine(&done);
        if tag != "zz155_msgpack_other" {
            assert!(run.accepted && run.clang_ok, "{s}");
        }
    }
}

/// The corpus direction of the split: the `read` templates stay and another
/// member of `endian` moves (the package's fixture splits the other way). The
/// corpus's five sites are `pin_none` (`units_stay`): every unit the refusal
/// pins already stays. Expected: no `pin_none` (kept, spelled, or refused with
/// a pin that cures it).
#[test]
fn zz155_msgpack_read_stays_other_moves() {
    let files = [("e.h", ZZ_E), ("r.h", ZZ_R), ("r.cpp", ZZ_C), ("main.cpp", ZZ_MM)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..]), ("r.cpp", &[][..])];
    let mut bad = Vec::new();
    for (tag, policy) in [
        ("zz155_msgpack_read_stays", "stay legacy::support::endian::read"),
        (
            "zz155_msgpack_read_reader_stay",
            "stay legacy::support::endian::read\nstay legacy::msgpack::Reader",
        ),
        (
            "zz155_msgpack_reader_stays",
            "stay legacy::msgpack::Reader\nstay legacy::support::endian::other",
        ),
    ] {
        let done = converge(tag, &files, &obs, policy);
        let s = report(tag, &done, &files);
        let run = engine(&done);
        if run.pin_none != 0 {
            bad.push(s);
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}
