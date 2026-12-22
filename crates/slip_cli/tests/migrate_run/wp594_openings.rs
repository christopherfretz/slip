//! WP-594 (spec/migrate.md §2.2, kind 3). One macro invocation can write
//! several openings of the root namespace, all at one place in the file. A
//! unit declared in only one of them ended the run with `fold_error`. Each
//! program here is built and run before and after the migration.
use super::wp438_judge::run_configured;
use super::wp463_ladders::rows;
use super::wp571_split::{LADDERS, OPEN, Run, WRAP, migrate};
use super::*;

/// The other translation unit of most programs.
const USER: &str = "namespace legacy { struct A { int x; }; int f(); }
int main() { return legacy::f() - legacy::A{3}.x; }
";
const F: &str = "int f() { return 3; }";
const A: &str = "struct A { int x; };";

/// The movers and stayers with ladders, and a line of the published patch.
type Moved<'a> = (usize, usize, &'a str);

fn counts(run: &Run) -> (usize, usize) {
    (run.side("movers").len(), run.side("stayers").len())
}

fn no_fold_error(name: &str, run: &Run) {
    for round in rows(&run.summary, "rounds") {
        assert!(matches!(get_field(round, "fold_error"), None | Some(Value::Null)), "{name}");
    }
}

/// Without ladders the invocation is one refused site and every unit in it
/// stays. With them the run gives `moved`.
fn both(name: &str, main: &str, extra: &[(&str, &str)], policy: &str, moved: Moved<'_>) {
    let (movers, stayers, line) = moved;
    let run = migrate(&format!("wp594-{name}-plain"), main, extra, policy, &[], None);
    no_fold_error(name, &run);
    assert_eq!(run.stop(), "refusal_free", "{name}: {:?}", run.summary);
    assert_eq!(counts(&run), (0, movers + stayers), "{name}: {:?}", run.summary);
    assert!(run.patch.is_empty(), "{name}: {}", run.patch);
    let reasons = get_field(&rows(&run.summary, "rounds")[0], "sites_by_reason").unwrap();
    assert!(get_u64(reasons, "macro_body").is_some_and(|n| n > 0), "{name}: {reasons:?}");

    let run = migrate(&format!("wp594-{name}-ladders"), main, extra, policy, LADDERS, None);
    no_fold_error(name, &run);
    assert_eq!(counts(&run), (movers, stayers), "{name}: {:?}", run.summary);
    assert_eq!(line.is_empty(), run.patch.is_empty(), "{name}: {}", run.patch);
    assert!(run.patch.contains(line), "{name}: {}", run.patch);
}

/// `A` is only in the first opening, or `f` only in the last. The definition
/// writes both openings, so its two names change together.
#[test]
fn wp594_a_unit_of_one_opening_moves_with_the_other() {
    let user = [("b.cpp", USER)];
    for (name, body) in [
        ("first", format!("namespace legacy {{ {A} int f(); }} namespace legacy {{ {F} }}")),
        ("last", format!("namespace legacy {{ int f(); }} namespace legacy {{ {A} {F} }}")),
        ("empty-last", format!("namespace legacy {{ {A} {F} }} namespace legacy {{ }}")),
        ("empty-first", format!("namespace legacy {{ }} namespace legacy {{ {A} {F} }}")),
        (
            "three",
            format!(
                "namespace legacy {{ {A} }} namespace legacy {{ int f(); }} namespace legacy {{ {F} }}"
            ),
        ),
    ] {
        let main = format!("#define BOTH {body}\nBOTH\n");
        both(name, &main, &user, "", (2, 0, "+#define BOTH namespace acme"));
    }
}

/// An explicit instantiation is attributed to the opening that holds it,
/// although an empty one with the same range follows.
#[test]
fn wp594_an_instantiation_beside_an_empty_opening() {
    let main = "#define ALL namespace legacy { template <class T> struct S { T v; int m() { return 3; } }; } \
         namespace legacy { template struct S<int>; } namespace legacy { }\n\
         ALL\nint main() { return legacy::S<int>().m() - 3; }\n";
    for (mode, options) in [("plain", &[][..]), ("ladders", LADDERS)] {
        let run = migrate(&format!("wp594-instantiation-{mode}"), main, &[], "", options, None);
        no_fold_error(mode, &run);
        assert_eq!(counts(&run), (0, 1), "{mode}: {:?}", run.summary);
    }
}

/// Only one of the two openings can be written. An image that writes that one
/// alone splits `f` and does not link.
#[test]
fn wp594_an_opening_that_cannot_be_written_keeps_its_units() {
    let user = ("b.cpp", USER);
    let both_of = |declared: &str| {
        format!(
            "{OPEN}#define BOTH(N) OPEN {{ {A} {declared} }} namespace N {{ {F} }}\nBOTH(legacy)\n"
        )
    };
    both("argument", &both_of("int f();"), &[user], "", (0, 2, ""));
    // The first opening has nothing the second one needs, so `A` moves.
    both("disjoint", &both_of(""), &[user], "", (1, 1, "+#define OPEN namespace acme"));
    let main = format!(
        "{WRAP}#define BOTH namespace legacy {{ {A} int f(); }} WRAP(namespace legacy {{ {F} }})\nBOTH\n"
    );
    both("stringized", &main, &[user], "", (0, 2, ""));
    let header = format!(
        "#pragma once\n{OPEN}#define BOTH(N) OPEN {{ {A} int f(); }} namespace N {{ {F} }}\n"
    );
    both(
        "shared-header",
        "#include \"both.h\"\nBOTH(legacy)\n",
        &[
            user,
            ("c.cpp", "#include \"both.h\"\nBOTH(other)\nint h() { return other::f(); }\n"),
            ("both.h", &header),
        ],
        "",
        (0, 2, ""),
    );
    let two = format!("#define TWO(P, Q) namespace P {{ {A} }} namespace Q {{ {F} }}\n");
    both("two-arguments", &format!("{two}TWO(legacy, legacy)\n"), &[user], "", (0, 2, ""));
}

/// The last opening goes on in the file, so the openings of the invocation
/// end at different places.
#[test]
fn wp594_an_opening_that_goes_on_in_the_file() {
    let user = [("b.cpp", USER)];
    let head = format!("#define HEAD namespace legacy {{ {A} }} namespace legacy");
    let moved = (1, 1, "+#define HEAD namespace acme");
    both("tail", &format!("{head} {{\nHEAD\n{F}\n}}\n"), &user, "", moved);
    both("tail-brace", &format!("{head}\nHEAD {{\n{F}\n}}\n"), &user, "", moved);
    let main = format!("{head} {{\nHEAD\n{F}\nint g() {{ return 1; }}\n}}\n");
    let moved = (1, 2, "+#define HEAD namespace acme");
    both("tail-stay", &main, &user, "stay legacy::g\n", moved);
    // Only the empty opening moves. A file cut at `A` cannot leave the first one.
    let empty = "#define HEAD namespace legacy { } namespace legacy {\nHEAD\n";
    let moved = (0, 2, "+#define HEAD namespace acme { } namespace legacy");
    both("tail-empty", &format!("{empty}{A}\n{F}\n}}\n"), &user, "", moved);
    let main = format!(
        "#define HEAD namespace legacy {{ {A} {F} }} namespace other {{\nHEAD\nint o();\n}}\n"
    );
    both("tail-other", &main, &user, "", (2, 0, "+#define HEAD namespace acme"));
    let main = format!(
        "#define HEAD namespace other {{ int o(); }} namespace legacy {{\nHEAD\n{A}\n{F}\n}}\n"
    );
    let run = migrate("wp594-other-first", &main, &user, "", &[], None);
    no_fold_error("other-first", &run);
    assert_eq!(counts(&run), (2, 0), "{:?}", run.summary);
}

/// Two openings of one macro body, one inside the other, end at different
/// places. Each has its own members.
#[test]
fn wp594_a_nested_opening_of_the_same_invocation() {
    let user = "namespace legacy { int g(); namespace a { int f(); } }
int main() { return legacy::a::f() - legacy::g(); }
";
    let main = format!(
        "#define O namespace legacy {{ namespace a {{\nO {F} }} int g() {{ return 3; }} }}\n"
    );
    for (mode, options) in [("plain", &[][..]), ("ladders", LADDERS)] {
        let tag = format!("wp594-nested-{mode}");
        let run = migrate(&tag, &main, &[("b.cpp", user)], "", options, None);
        no_fold_error(mode, &run);
        assert_eq!(counts(&run), (2, 0), "{mode}: {:?}", run.summary);
    }
}

/// A stay in one opening keeps only its own unit.
#[test]
fn wp594_a_stay_in_one_opening() {
    let main =
        format!("#define BOTH namespace legacy {{ {A} }} namespace legacy {{ {F} }}\nBOTH\n");
    both("stay", &main, &[("b.cpp", USER)], "stay legacy::f\n", (1, 1, "+namespace acme"));
}

/// The opening is an argument. The macro can write it beside other text, or
/// twice. Then the two copies stay alike.
#[test]
fn wp594_an_opening_given_as_an_argument() {
    let user = [("b.cpp", USER)];
    let whole = format!("#define M namespace legacy {{ {A} {F} }}\n");
    let moved = (2, 0, "+#define M namespace acme");
    both("only-argument", &format!("{whole}#define ID(x) x\nID(M)\n"), &user, "", moved);
    let main = format!("{whole}#define THEN(x) x int z = 1;\nTHEN(M)\n");
    both("argument-then-text", &main, &user, "", moved);
    let twice = "#define TWICE(x) x namespace other { x }\n";
    both("twice", &format!("{whole}{twice}TWICE(M)\n"), &user, "", (0, 2, ""));
    // The program wa_k2_one_expansion_two_copies_keeps_both checks by site.
    let header =
        format!("#define M namespace legacy {{ inline int g() {{ return 1; }} }}\n{twice}");
    let main =
        "#include \"m.h\"\nTWICE(M)\nint main() { return legacy::g() + other::legacy::g(); }\n";
    both("two-copies", main, &[("m.h", &header)], "", (0, 1, ""));
}

/// The refusal of an argument's opening names the cause, although the
/// invocation starts before the argument. The macro writes other text too, so
/// the range of the opening is the argument's.
#[test]
fn wp594_a_read_only_opening_given_as_an_argument() {
    let root = test_root("wp594-read-only");
    let extra = [("b.cpp", USER), ("dep/m.h", "#define M(T) namespace legacy { T }\n")];
    let main = format!("#include \"dep/m.h\"\n#define THEN(x) x int z = 1;\nTHEN(M({A} {F}))\n");
    let summary = run_configured(&root, "5", &main, "", &extra, &[], |_| ());
    let pins = get_field(&rows(&summary, "rounds")[0], "macro_block_new_pins_by_cause").unwrap();
    assert_eq!(get_u64(pins, "read_only_definition"), Some(2), "{pins:?}");
}

/// Two inclusions of one header open at one place and take different braces.
/// The row of the opening covers both, whichever comes first.
#[test]
fn wp594_an_opening_with_the_braces_of_two_inclusions() {
    let header = "namespace legacy
#ifdef Q
{ int f(); }
#else
{ inline int g() { return 1; } }
#endif
";
    let include = "#include \"x.h\"\n";
    let rest = "namespace legacy { int f() { return 1; } }
int main() { return legacy::f() - legacy::g(); }
";
    for (name, main) in [
        ("lower-last", format!("{include}#define Q\n{include}{rest}")),
        ("lower-first", format!("#define Q\n{include}#undef Q\n{include}{rest}")),
    ] {
        for (mode, options) in [("plain", &[][..]), ("ladders", LADDERS)] {
            let tag = format!("wp594-{name}-{mode}");
            let run = migrate(&tag, &main, &[("x.h", header)], "", options, None);
            no_fold_error(&tag, &run);
            assert_eq!(counts(&run), (2, 0), "{tag}: {:?}", run.summary);
        }
    }
}

/// The opening around an `#include` holds what the included file writes, but
/// not at the included file's offsets. Here those would cut `s` in two.
#[test]
fn wp594_an_instantiation_in_a_file_included_in_an_opening() {
    let main = format!(
        "namespace legacy {{\ntemplate <class T> struct S {{ T v; }};\n#include \"x.h\"\n//{}\n\
         int s();          \nint t();\n}}\nint main() {{ return legacy::S<int>().v; }}\n",
        "-".repeat(200)
    );
    let mut header =
        "#define INSTANTIATE_S template struct S<int>;\nnamespace a { int k(); }\n//".to_owned();
    let dashes = main.find("s();").unwrap() - header.len() - 1;
    header.push_str(&"-".repeat(dashes));
    header.push_str("\nINSTANTIATE_S\n");
    let run = migrate("wp594-included", &main, &[("x.h", &header)], "", &[], None);
    no_fold_error("included", &run);
    assert_eq!(counts(&run), (4, 0), "{:?}", run.summary);
}
