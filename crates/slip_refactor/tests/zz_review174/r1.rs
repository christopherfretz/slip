//! Review probes for WP-423, first round (zz, not for merge). Each test states
//! the behaviour the review expects; a failing test is a finding.

use super::*;

fn report174(tag: &str, done: &Done, files: &[(&str, &str)]) -> String {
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

/// Converges, then stays every pin the requalifier asks for, up to `limit`
/// times. Every round must pin something (no `pin_none`); returns the last run
/// and the number of pin rounds it took.
fn cure174(
    tag: &str,
    files: &[(&str, &str)],
    obs: &[(&str, &[&str])],
    policy: &str,
    limit: usize,
) -> (Done, usize, String) {
    let mut policy = policy.to_owned();
    let mut log = String::new();
    for round in 0..=limit {
        let t = format!("{tag}_{round}");
        let done = converge(&t, files, obs, &policy);
        let s = report174(&t, &done, files);
        log.push_str(&s);
        let run = engine(&done);
        assert_eq!(run.pin_none, 0, "{log}");
        if run.refusals.is_empty() || round == limit {
            return (done, round, log);
        }
        assert!(!run.pins.is_empty(), "refusal with no pin: {log}");
        for p in &run.pins {
            policy.push_str(&format!("\nstay {}", p.trim_end_matches("()")));
        }
    }
    unreachable!()
}

const P174_SUPPORT: &str = "namespace support { namespace endian {
template <typename V, endianness E> V read(const void *p) { return *(const V *)p; }
template <typename V> V read(const void *p, endianness) { return *(const V *)p; }
inline int other() { return 0; }
}
inline int s0() { return 0; }
}";
const P174_R: &str = "#pragma once
#include \"e.h\"
namespace legacy { namespace msgpack {
constexpr endianness Endianness = endianness::big;
struct Reader { const char *Current; template <class T> int readInt(); int read(); };
}}
";
const P174_CLIENT: &str = "#include \"r.h\"
using namespace legacy;
template <class T> int h(const char *p) { return (int)support::endian::read<T, endianness::big>(p); }
int k() { return support::endian::other(); }
int user() { char c = 0; return h<char>(&c) + k(); }
";
const P174_MAIN: &str = "int user();\nint main() { return user(); }\n";

/// Attack 2: the leader namespace also has an empty opening alone in a root
/// opening of its own (no unit in that root). The shared root's `support`
/// opening is retained whole once its movers stay, but the empty root's
/// opening of `support` still moves. Expected: never `pin_none`, and the site
/// is cured within a few pin rounds (or accepted), Clang accepting the image.
#[test]
fn zz174_empty_leader_opening_alone_in_its_root() {
    let e = format!(
        "#pragma once\nnamespace legacy {{\nenum class endianness {{ big, little }};\n\
         inline int u0() {{ return 0; }}\n{P174_SUPPORT}\n}}\nnamespace legacy {{ namespace support {{}} }}\n"
    );
    let files = [("e.h", e.as_str()), ("r.h", P174_R), ("r.cpp", P174_CLIENT), ("main.cpp", P174_MAIN)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..]), ("r.cpp", &[][..])];
    let (done, rounds, log) =
        cure174("zz174_empty_root", &files, &obs, "stay legacy::support::endian::read", 4);
    let run = engine(&done);
    assert!(run.refusals.is_empty(), "not cured after {rounds} pin rounds: {log}");
    assert!(run.clang_ok, "{log}");
    assert_eq!(case_exits(&done, &["main.cpp", "r.cpp"]), (Some(0), Some(0)), "{log}");
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{log}");
    }
}

/// Attack 2: the leader's opening holds an `#include` (an include barrier), so
/// W1 cannot carry it whole. The narrowed root pin must fall back to pinning
/// the containing root so the site still converges (no `pin_none`).
#[test]
fn zz174_include_in_leader_opening_falls_back_to_the_root() {
    let support = P174_SUPPORT.replace("inline int s0() { return 0; }", "#include \"sx.h\"");
    let e = format!(
        "#pragma once\nnamespace legacy {{\nenum class endianness {{ big, little }};\n\
         inline int u0() {{ return 0; }}\ninline int u1() {{ return 1; }}\n{support}\n}}\n"
    );
    let sx = "inline int s0() { return 0; }\n";
    let files = [
        ("e.h", e.as_str()),
        ("sx.h", sx),
        ("r.h", P174_R),
        ("r.cpp", P174_CLIENT),
        ("main.cpp", P174_MAIN),
    ];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..]), ("r.cpp", &[][..])];
    let (done, rounds, log) =
        cure174("zz174_incl", &files, &obs, "stay legacy::support::endian::read", 4);
    let run = engine(&done);
    assert!(run.refusals.is_empty(), "not cured after {rounds} pin rounds: {log}");
    assert!(run.clang_ok, "{log}");
    assert_eq!(case_exits(&done, &["main.cpp", "r.cpp"]), (Some(0), Some(0)), "{log}");
}

/// Attack 1: movers in the split root name the wholly retained nested
/// namespace (a qualified call and a namespace alias declared after it). With
/// no moving shell of `support` left, the movers' names must be written to
/// reach `legacy::support`. Expected: accepted, Clang accepts, exits 0,
/// verified.
#[test]
fn zz174_movers_name_the_retained_namespace() {
    let x = "#pragma once
namespace legacy {
inline int m0() { return 1; }
namespace support { inline int s0() { return 2; } inline int s1() { return 3; } }
inline int m1() { return support::s0() + 1; }
namespace sp = support;
inline int m2() { return sp::s1() + m1(); }
}
";
    let m = "#include \"x.h\"
int main() { return legacy::m0() + legacy::m2() + legacy::sp::s0() - legacy::support::s1() == 6 ? 0 : 1; }
";
    let files = [("x.h", x), ("main.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..])];
    let (done, rounds, log) = cure174(
        "zz174_names",
        &files,
        &obs,
        "stay legacy::support::s0\nstay legacy::support::s1",
        3,
    );
    let run = engine(&done);
    eprintln!("ZZ zz174_names rounds={rounds}");
    assert!(run.accepted && run.clang_ok, "{log}");
    assert_eq!(case_exits(&done, &["main.cpp"]), (Some(0), Some(0)), "{log}");
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{log}");
    }
}

/// Attack 1: the retained namespace is reopened in another header with a
/// mover, and a sibling opening of the same name in the same parent holds a
/// mover. Expected: accepted, Clang accepts, exits 0, verified.
#[test]
fn zz174_retained_namespace_reopened_with_movers() {
    let a = "#pragma once
namespace legacy {
inline int m0() { return 1; }
namespace support { inline int s0() { return 2; } }
namespace support { inline int mv0() { return s0() + 1; } }
}
";
    let b = "#pragma once
#include \"a.h\"
namespace legacy { namespace support { inline int mv1() { return s0() + mv0(); } } }
";
    let m = "#include \"b.h\"
using namespace legacy;
int main() { return m0() + support::mv1() + legacy::support::s0() == 8 ? 0 : 1; }
";
    let files = [("a.h", a), ("b.h", b), ("main.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..])];
    let (done, rounds, log) = cure174("zz174_reopen", &files, &obs, "stay legacy::support::s0", 3);
    let run = engine(&done);
    eprintln!("ZZ zz174_reopen rounds={rounds}");
    assert!(run.accepted && run.clang_ok, "{log}");
    assert_eq!(case_exits(&done, &["main.cpp"]), (Some(0), Some(0)), "{log}");
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{log}");
    }
}

/// Attack 1: a two-level all-stayer subtree (`a` with nested `b`) beside a
/// mover, retained whole, with an inline namespace child that also stays.
/// Expected: accepted, Clang accepts, exits 0, verified.
#[test]
fn zz174_two_level_subtree_with_inline_child() {
    let x = "#pragma once
namespace legacy {
inline int m0() { return 1; }
namespace a { inline int s0() { return 2; } namespace b { inline int s1() { return 3; } } inline namespace v1 { inline int s2() { return 4; } } }
inline int m1() { return a::b::s1() + a::s2(); }
}
";
    let m = "#include \"x.h\"
int main() { return legacy::m0() + legacy::m1() + legacy::a::s0() + legacy::a::v1::s2() == 14 ? 0 : 1; }
";
    let files = [("x.h", x), ("main.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..])];
    let (done, rounds, log) = cure174(
        "zz174_two_level",
        &files,
        &obs,
        "stay legacy::a::s0\nstay legacy::a::b::s1\nstay legacy::a::v1::s2",
        3,
    );
    let run = engine(&done);
    eprintln!("ZZ zz174_two_level rounds={rounds}");
    assert!(run.accepted && run.clang_ok, "{log}");
    assert_eq!(case_exits(&done, &["main.cpp"]), (Some(0), Some(0)), "{log}");
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{log}");
    }
}

/// Attack 1 (inline namespaces): the carried child is itself an inline
/// namespace and a mover names its member through the inline set. Expected:
/// accepted, Clang accepts, exits 0, verified.
#[test]
fn zz174_inline_child_carried_whole() {
    let x = "#pragma once
namespace legacy {
inline int m0() { return 1; }
inline namespace v1 { inline int s2() { return 4; } }
inline int m1() { return s2() + 1; }
}
";
    let m = "#include \"x.h\"
int main() { return legacy::m0() + legacy::m1() + legacy::s2() == 10 ? 0 : 1; }
";
    let files = [("x.h", x), ("main.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..])];
    let (done, rounds, log) = cure174("zz174_inline", &files, &obs, "stay legacy::v1::s2", 3);
    let run = engine(&done);
    eprintln!("ZZ zz174_inline rounds={rounds}");
    assert!(run.accepted && run.clang_ok, "{log}");
    assert_eq!(case_exits(&done, &["main.cpp"]), (Some(0), Some(0)), "{log}");
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{log}");
    }
}

/// Attack 1 (inline namespaces, reopening in another file): the inline child
/// carried whole is the only opening that writes `inline`; another header
/// reopens `legacy::v1` without `inline` and holds a mover. On main the
/// moving side kept an `inline namespace v1 {}` shell, so the other header's
/// opening extended an inline `acme::v1`. Expected: accepted, Clang accepts,
/// exits 0, verified (the moving `v1` must stay inline in the image).
#[test]
fn zz174_inline_child_reopened_without_inline_elsewhere() {
    let a = "#pragma once
namespace legacy {
inline int m0() { return 1; }
inline namespace v1 { inline int s() { return 2; } }
}
";
    let b = "#pragma once
#include \"a.h\"
namespace legacy { namespace v1 { inline int mv() { return 3; } } }
";
    let m = "#include \"b.h\"
int main() { return legacy::m0() + legacy::mv() + legacy::s() == 6 ? 0 : 1; }
";
    let files = [("a.h", a), ("b.h", b), ("main.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..])];
    let (done, rounds, log) = cure174("zz174_inline_reopen", &files, &obs, "stay legacy::v1::s", 3);
    let run = engine(&done);
    eprintln!("ZZ zz174_inline_reopen rounds={rounds}");
    assert!(run.accepted && run.clang_ok, "{log}");
    assert_eq!(case_exits(&done, &["main.cpp"]), (Some(0), Some(0)), "{log}");
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{log}");
    }
}

/// Attack 1: a compound (`a::b`) child carried whole, named by a mover.
#[test]
fn zz174_compound_child_carried_whole() {
    let x = "#pragma once
namespace legacy {
inline int m0() { return 1; }
namespace a::b { inline int s3() { return 3; } }
inline int m2() { return a::b::s3() + 1; }
}
";
    let m = "#include \"x.h\"
int main() { return legacy::m0() + legacy::m2() + legacy::a::b::s3() == 8 ? 0 : 1; }
";
    let files = [("x.h", x), ("main.cpp", m)];
    let obs: Vec<(&str, &[&str])> = vec![("main.cpp", &[][..])];
    let (done, rounds, log) = cure174("zz174_compound", &files, &obs, "stay legacy::a::b::s3", 3);
    let run = engine(&done);
    eprintln!("ZZ zz174_compound rounds={rounds}");
    assert!(run.accepted && run.clang_ok, "{log}");
    assert_eq!(case_exits(&done, &["main.cpp"]), (Some(0), Some(0)), "{log}");
    if verify_target() {
        assert_eq!(run.verified, Some(true), "{log}");
    }
}
