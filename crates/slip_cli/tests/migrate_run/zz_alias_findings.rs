//! Probes for owned namespace aliases (`docs/wp/WP-776.md`). Each test states the wanted end.
use super::wp571_split::{LADDERS, Run, migrate_at};
use super::*;

const JUDGED: &[&str] = &["--judged-control"];

/// Three movers that no alias and no failing unit reads.
const OTHER: &str = "#pragma once
namespace legacy::out { inline int o1() { return 1; } inline int o2() { return 2; } struct O { int v; }; }
";
const OTHER_UNIT: &str = "#include \"o.h\"
int c() { return legacy::out::o1() + legacy::out::o2() + legacy::out::O{1}.v; }
";

fn moved(run: &Run) -> Option<u64> {
    get_u64(run.summary.get("stayer_census")?, "movers")
}

fn go(tag: &str, main: &str, files: &[(&str, &str)], policy: &str, options: &[&str]) -> Run {
    let tag = format!("zz-{tag}{}", options.concat());
    let mut all = vec![("o.h", OTHER), ("c.cpp", OTHER_UNIT)];
    all.extend(files);
    migrate_at("c++20", &tag, main, &all, policy, options, None)
}

/// A header alias, and one unit that sees only the read-only part of its target. The refuted
/// alias may hold `f`, but not the three units of `legacy::out`.
#[test]
fn zz_header_alias_seen_without_the_owned_opening_does_not_reject_the_run() {
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy::in { inline int d() { return 7; } }\n"),
        ("h.h", "#pragma once\nnamespace legacy::in { inline int f() { return 7; } }\n"),
        ("al.h", "#pragma once\n#include \"dep/d.h\"\nnamespace L = legacy::in;\n"),
        ("b.cpp", "#include \"al.h\"\n"),
    ];
    let main = "#include \"h.h\"\n#include \"al.h\"\nint main() { return L::f(); }\n";
    for options in [LADDERS, &[], JUDGED] {
        let run = go("unseen", main, &files, "", options);
        let stop = get_str(&run.summary, "stop_reason");
        assert_eq!((stop, moved(&run)), (Some("refusal_free"), Some(3)), "{options:?}");
        assert_eq!(run.code, 7);
    }
}

/// The same with an owned part that stays and an empty opening of what moves.
#[test]
fn zz_header_alias_seen_with_an_empty_opening_does_not_reject_the_run() {
    let files = [
        (
            "al.h",
            "#pragma once\nnamespace legacy::in { inline int st() { return 7; } }\n\
             namespace legacy::in { }\nnamespace L = legacy::in;\n",
        ),
        ("m.h", "#pragma once\nnamespace legacy::in { inline int f() { return 7; } }\n"),
        ("b.cpp", "#include \"al.h\"\nint t() { return 7; }\n"),
    ];
    let main = "#include \"al.h\"\n#include \"m.h\"\nint t();\n\
                int main() { return L::f() == 7 ? t() : 1; }\n";
    for options in [LADDERS, &[], JUDGED] {
        let run = go("empty", main, &files, "stay legacy::in::st()\n", options);
        let stop = get_str(&run.summary, "stop_reason");
        assert_eq!((stop, moved(&run)), (Some("refusal_free"), Some(3)), "{options:?}");
        assert_eq!(run.code, 7);
    }
}

/// A specialization that is written through the alias. The run has to end with a summary, and
/// `legacy::out` moves.
#[test]
fn zz_a_specialization_written_through_an_alias_ends_the_run_in_order() {
    let class = "template <class T> struct B { int v = 7; };";
    let function = "template <class T> int g(T) { return 3; }";
    let variable = "template <class T> constexpr int g = 3;";
    for (tag, member, special, value) in [
        ("class", class, "template <> struct L::B<char> { int v = 7; };", "L::B<char>{}.v"),
        ("partial", class, "template <class T> struct L::B<T*> { int v = 7; };", "L::B<int*>{}.v"),
        ("function", function, "template <> int L::g<char>(char) { return 7; }", "L::g('a')"),
        ("variable", variable, "template <> constexpr int L::g<char> = 7;", "L::g<char>"),
    ] {
        let header = format!("#pragma once\nnamespace legacy::in {{ {member} }}\n");
        let main = format!(
            "#include \"h.h\"\nnamespace L = legacy::in;\n{special}\nint main() {{ return {value}; }}\n"
        );
        let run = go(&format!("special-{tag}"), &main, &[("h.h", &*header)], "", JUDGED);
        assert!(moved(&run) >= Some(3), "{tag}");
        assert_eq!(run.code, 7, "{tag}");
    }
}

/// Two headers declare the same alias again and a read-only part of its target stays. Every
/// use names a mover, so both lines are to name the new namespace.
#[test]
fn zz_an_alias_declared_again_in_another_file_moves_with_its_uses() {
    let line = "#pragma once\nnamespace L = legacy::in;\n";
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy::in { inline int d() { return 7; } }\n"),
        ("h.h", "#pragma once\nnamespace legacy::in { inline int f() { return 7; } }\n"),
        ("r1.h", line),
        ("r2.h", line),
    ];
    let main = "#include \"dep/d.h\"\n#include \"h.h\"\n#include \"r1.h\"\n#include \"r2.h\"\n\
                int main() { return L::f(); }\n";
    for options in [LADDERS, &[], JUDGED] {
        let run = go("again", main, &files, "", options);
        let stop = get_str(&run.summary, "stop_reason");
        assert_eq!((stop, moved(&run)), (Some("refusal_free"), Some(4)), "{options:?}");
        assert_eq!(run.code, 7);
    }
}

/// The target leaves out an inline namespace on its path. The site ladders publish
/// `legacy::out` for this program before the change, and nothing after it
/// (`route_pins_empty`).
#[test]
fn zz_an_alias_target_below_an_inline_namespace_does_not_reject_the_run() {
    let header = "#pragma once\nnamespace legacy::in { inline namespace v1 { namespace w { \
                  inline int f() { return 7; } } } }\n";
    let main = "#include \"h.h\"\nnamespace L = legacy::in::w;\nint main() { return L::f(); }\n";
    for options in [JUDGED, &[], LADDERS] {
        let run = go("inline", main, &[("h.h", header)], "", options);
        assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{options:?}");
        assert!(moved(&run) >= Some(3), "{options:?}");
    }
}

/// A using-directive through an alias that is declared in a moved opening. Its two edits
/// overlap (`buried`), and the run ends without an image.
#[test]
fn zz_a_directive_through_an_alias_in_a_moved_opening_does_not_end_the_run() {
    let header = "#pragma once\nnamespace legacy::in { inline int f() { return 7; } }\n";
    let main = "#include \"h.h\"\nnamespace legacy { namespace L = in; }\n\
                int main() { using namespace legacy::L; return f(); }\n";
    for options in [&[][..], LADDERS, JUDGED] {
        let run = go("buried", main, &[("h.h", header)], "", options);
        assert_eq!(get_str(&run.summary, "stop_reason"), Some("refusal_free"), "{options:?}");
        assert!(moved(&run) >= Some(3), "{options:?}");
    }
}

/// The target is the inline namespace itself. Kills "the nominee of the alias is counted as a
/// written component" (`image_spelling`).
#[test]
fn zz_an_alias_of_an_inline_namespace_moves() {
    let header = "#pragma once\nnamespace legacy::in { inline namespace v1 { \
                  inline int f() { return 7; } } }\n";
    let main = "#include \"h.h\"\nnamespace L = legacy::in::v1;\nint main() { return L::f(); }\n";
    for options in [JUDGED, LADDERS] {
        let run = go("inline-self", main, &[("h.h", header)], "", options);
        assert_eq!(moved(&run), Some(4), "{options:?}: {}", run.patch);
        assert!(run.patch.contains("+namespace L = acme::in::v1;"), "{}", run.patch);
        assert_eq!(run.code, 7);
    }
}

/// A function that stays has a directive through an alias of a turned alias. Kills "an alias of a
/// turned alias is not turned" (the classifier's `turned`).
#[test]
fn zz_a_directive_through_a_chain_in_a_function_that_stays_writes_the_names() {
    let header = "#pragma once\nnamespace legacy::in { inline int f() { return 7; } }\n";
    let main = "#include \"h.h\"\nnamespace L = legacy::in;\nnamespace M = L;\n\
                namespace legacy::app { int z() { using namespace M; return f(); } }\n\
                int main() { return legacy::app::z(); }\n";
    for options in [JUDGED, LADDERS] {
        let policy = "stay legacy::app::z()\n";
        let run = go("chain-stay", main, &[("h.h", header)], policy, options);
        assert_eq!(moved(&run), Some(4), "{options:?}: {}", run.patch);
        assert!(run.patch.contains("return ::acme::in::f();"), "{options:?}: {}", run.patch);
        assert_eq!(run.code, 7);
    }
}

/// The program of `limit_an_alias_before_the_owned_opening_holds_a_unit` in the ordinary mode.
/// Kills "a refused alias target names no unit" (`alias_subjects` in `holder_and_found`).
#[test]
fn zz_a_refused_alias_target_holds_its_own_unit_only() {
    let files = [
        ("dep/d.h", "#pragma once\nnamespace legacy::in { inline int d() { return 7; } }\n"),
        (
            "h.h",
            "#pragma once\nnamespace legacy::in { inline int f() { return 7; } \
             inline int g() { return 7; } }\n",
        ),
    ];
    let main = "#include \"dep/d.h\"\nnamespace L = legacy::in;\n#include \"h.h\"\n\
                int main() { return L::f(); }\n";
    let run = go("early", main, &files, "", &[]);
    assert_eq!(moved(&run), Some(4), "{}", run.patch);
    assert_eq!(run.code, 7);
}
