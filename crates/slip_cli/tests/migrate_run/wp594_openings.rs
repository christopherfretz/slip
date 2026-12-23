//! WP-594 (spec/migrate.md §2.2, kind 3). One macro invocation can write
//! several openings of the root namespace, all at one place in the file. A
//! unit declared in only one of them ended the run with `fold_error`. Each
//! program here is built and run before and after the migration.
use super::wp438_judge::run_configured;
use super::wp463_ladders::rows;
use super::wp567_member_qualifier::verify_whole_image;
use super::wp571_split::{LADDERS, OPEN, Run, WRAP, migrate, migrate_at};
use super::*;

/// The other translation unit of most programs.
const USER: &str = "namespace legacy { struct A { int x; }; int f(); }
int main() { return legacy::f() - legacy::A{3}.x; }
";
const F: &str = "int f() { return 3; }";
const A: &str = "struct A { int x; };";

/// How a run ends: the stop reason, the movers and stayers, and a line of the
/// published patch. An empty line stands for no patch.
type Moved<'a> = (&'a str, usize, usize, &'a str);

/// The standards of the programs that do not run at C++20.
const STANDARDS: [&str; 2] = ["c++17", "c++23"];
/// Verify rejected a reader of the unit.
const REJECTED: &str = "S8:verify_rejected";
const MODES: [(&str, &[&str]); 2] = [("plain", &[]), ("ladders", LADDERS)];

fn counts(run: &Run) -> (usize, usize) {
    (run.side("movers").len(), run.side("stayers").len())
}

fn no_fold_error(name: &str, run: &Run) {
    for round in rows(&run.summary, "rounds") {
        assert!(matches!(get_field(round, "fold_error"), None | Some(Value::Null)), "{name}");
    }
}

fn ends(name: &str, run: &Run, (stop, movers, stayers, line): Moved<'_>) {
    no_fold_error(name, run);
    assert_eq!(run.stop(), stop, "{name}: {:?}", run.summary);
    assert_eq!(counts(run), (movers, stayers), "{name}: {:?}", run.summary);
    assert_eq!(line.is_empty(), run.patch.is_empty(), "{name}: {}", run.patch);
    assert!(run.patch.contains(line), "{name}: {}", run.patch);
}

/// The refused sites of the first round for `reason`.
fn sites(run: &Run, reason: &str) -> Option<u64> {
    get_u64(get_field(&rows(&run.summary, "rounds")[0], "sites_by_reason").unwrap(), reason)
}

/// The units that stay, each with the rule that keeps it.
fn kept(run: &Run) -> Vec<(&str, &str)> {
    let census = get_field(&run.summary, "stayer_census").unwrap();
    let mut kept: Vec<_> = rows(census, "rows")
        .iter()
        .map(|row| (get_str(row, "name").unwrap(), get_str(row, "rule").unwrap()))
        .collect();
    kept.sort_unstable();
    kept
}

/// Without ladders the invocation is one refused site and every unit in it
/// stays. With them the run gives `moved`.
fn both(name: &str, main: &str, extra: &[(&str, &str)], policy: &str, moved: Moved<'_>) {
    both_at("c++20", name, main, extra, policy, moved);
}

fn both_at(
    standard: &str,
    name: &str,
    main: &str,
    extra: &[(&str, &str)],
    policy: &str,
    moved: Moved<'_>,
) {
    let tag = format!("wp594-{name}-{standard}-plain");
    let run = migrate_at(standard, &tag, main, extra, policy, &[], None);
    ends(&tag, &run, ("refusal_free", 0, moved.1 + moved.2, ""));
    assert!(sites(&run, "macro_body").is_some_and(|n| n > 0), "{tag}: {:?}", run.summary);

    let tag = format!("wp594-{name}-{standard}-ladders");
    let run = migrate_at(standard, &tag, main, extra, policy, LADDERS, None);
    ends(&tag, &run, moved);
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
        both(name, &main, &user, "", ("refusal_free", 2, 0, "+#define BOTH namespace acme"));
    }
}

/// An explicit instantiation is attributed to the opening that holds it,
/// although an empty one with the same range follows.
#[test]
fn wp594_an_instantiation_beside_an_empty_opening() {
    let main = "#define ALL namespace legacy { template <class T> struct S { T v; int m() { return 3; } }; } \
         namespace legacy { template struct S<int>; } namespace legacy { }\n\
         ALL\nint main() { return legacy::S<int>().m() - 3; }\n";
    // Only the empty opening moves.
    both("instantiation", main, &[], "", ("refusal_free", 0, 1, "} namespace acme { }"));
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
    both("argument", &both_of("int f();"), &[user], "", ("base_verified", 0, 2, ""));
    // The first opening has nothing the second one needs, so `A` moves.
    both(
        "disjoint",
        &both_of(""),
        &[user],
        "",
        ("refusal_free", 1, 1, "+#define OPEN namespace acme"),
    );
    let main = format!(
        "{WRAP}#define BOTH namespace legacy {{ {A} int f(); }} WRAP(namespace legacy {{ {F} }})\nBOTH\n"
    );
    both("stringized", &main, &[user], "", ("base_verified", 0, 2, ""));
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
        ("base_verified", 0, 2, ""),
    );
    let two = format!("#define TWO(P, Q) namespace P {{ {A} }} namespace Q {{ {F} }}\n");
    both(
        "two-arguments",
        &format!("{two}TWO(legacy, legacy)\n"),
        &[user],
        "",
        ("base_verified", 0, 2, ""),
    );
}

/// The last opening goes on in the file, so the openings of the invocation
/// end at different places.
#[test]
fn wp594_an_opening_that_goes_on_in_the_file() {
    let user = [("b.cpp", USER)];
    let head = format!("#define HEAD namespace legacy {{ {A} }} namespace legacy");
    let moved = ("refusal_free", 1, 1, "+#define HEAD namespace acme");
    both("tail", &format!("{head} {{\nHEAD\n{F}\n}}\n"), &user, "", moved);
    both("tail-brace", &format!("{head}\nHEAD {{\n{F}\n}}\n"), &user, "", moved);
    let main = format!("{head} {{\nHEAD\n{F}\nint g() {{ return 1; }}\n}}\n");
    let moved = ("refusal_free", 1, 2, "+#define HEAD namespace acme");
    both("tail-stay", &main, &user, "stay legacy::g\n", moved);
    // Only the empty opening moves. A file cut at `A` cannot leave the first one.
    let empty = "#define HEAD namespace legacy { } namespace legacy {\nHEAD\n";
    let moved = ("refusal_free", 0, 2, "+#define HEAD namespace acme { } namespace legacy");
    both("tail-empty", &format!("{empty}{A}\n{F}\n}}\n"), &user, "", moved);
    let main = format!(
        "#define HEAD namespace legacy {{ {A} {F} }} namespace other {{\nHEAD\nint o();\n}}\n"
    );
    both("tail-other", &main, &user, "", ("refusal_free", 2, 0, "+#define HEAD namespace acme"));
    let main = format!(
        "#define HEAD namespace other {{ int o(); }} namespace legacy {{\nHEAD\n{A}\n{F}\n}}\n"
    );
    let run = migrate("wp594-other-first", &main, &user, "", &[], None);
    ends("other-first", &run, ("refusal_free", 2, 0, "namespace acme { struct A { int x; };"));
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
    for (mode, options) in MODES {
        let tag = format!("wp594-nested-{mode}");
        let run = migrate(&tag, &main, &[("b.cpp", user)], "", options, None);
        ends(
            &tag,
            &run,
            ("refusal_free", 2, 0, "namespace acme { namespace a { int f() { return 3; } }"),
        );
    }
}

/// A stay in one opening keeps only its own unit.
#[test]
fn wp594_a_stay_in_one_opening() {
    let main =
        format!("#define BOTH namespace legacy {{ {A} }} namespace legacy {{ {F} }}\nBOTH\n");
    both(
        "stay",
        &main,
        &[("b.cpp", USER)],
        "stay legacy::f\n",
        ("refusal_free", 1, 1, "+namespace acme"),
    );
}

/// The opening is an argument. The macro can write it beside other text, or
/// twice. Then the two copies stay alike.
#[test]
fn wp594_an_opening_given_as_an_argument() {
    let user = [("b.cpp", USER)];
    let whole = format!("#define M namespace legacy {{ {A} {F} }}\n");
    let moved = ("refusal_free", 2, 0, "+#define M namespace acme");
    both("only-argument", &format!("{whole}#define ID(x) x\nID(M)\n"), &user, "", moved);
    let main = format!("{whole}#define THEN(x) x int z = 1;\nTHEN(M)\n");
    both("argument-then-text", &main, &user, "", moved);
    let twice = "#define TWICE(x) x namespace other { x }\n";
    both("twice", &format!("{whole}{twice}TWICE(M)\n"), &user, "", ("base_verified", 0, 2, ""));
    // The program wa_k2_one_expansion_two_copies_keeps_both checks by site.
    let header =
        format!("#define M namespace legacy {{ inline int g() {{ return 1; }} }}\n{twice}");
    let main =
        "#include \"m.h\"\nTWICE(M)\nint main() { return legacy::g() + other::legacy::g(); }\n";
    both("two-copies", main, &[("m.h", &header)], "", ("base_verified", 0, 1, ""));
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
        for (mode, options) in MODES {
            let tag = format!("wp594-{name}-{mode}");
            let run = migrate(&tag, &main, &[("x.h", header)], "", options, None);
            ends(&tag, &run, ("refusal_free", 2, 0, "+namespace acme\n #ifdef Q"));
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
    ends("included", &run, ("refusal_free", 4, 0, "+int main() { return acme::S<int>().v; }"));
}

/// The class is in one opening and its members are defined in the other one.
/// When the last opening goes on in the file, its members are plain text and
/// the class stays with them.
#[test]
fn wp594_class_members_out_of_line_across_two_openings() {
    let class = "struct S { int v; int m(); static int c; };";
    let user = format!(
        "namespace legacy {{ {class} }}\n\
         int main() {{ legacy::S s{{3}}; return s.m() + legacy::S::c - 7; }}\n"
    );
    let user = [("b.cpp", user.as_str())];
    let members = "int S::m() { return v; } int S::c = 4;";
    let body = format!(
        "#define BOTH namespace legacy {{ {class} }} namespace legacy {{ {members} }}\nBOTH\n"
    );
    let tail = format!(
        "#define HEAD namespace legacy {{ {class} }} namespace legacy {{\nHEAD\n{members}\n}}\n"
    );
    for standard in STANDARDS {
        let moved = ("refusal_free", 1, 0, "+#define BOTH namespace acme");
        both_at(standard, "members-body", &body, &user, "", moved);
        both_at(standard, "members-tail", &tail, &user, "", ("base_verified", 0, 1, ""));
    }
}

/// A limit. The unit an invocation writes stays when a plain opening declares,
/// defines or instantiates it later, in the same file or in another one. This
/// is so for one opening too. The first three programs moved these units while
/// the second opening of an invocation was dropped.
#[test]
fn wp594_a_later_declaration_in_a_plain_opening_keeps_the_unit() {
    let instantiated = "#define BOTH namespace legacy { template <class T> struct J { static T x; }; \
         template <class T> T J<T>::x = 6; } namespace legacy { struct E { int e; }; }\n\
         BOTH\nnamespace legacy { template int J<int>::x; }\n\
         int main() { return legacy::J<int>::x - 6; }\n";
    let twice = "#define M namespace legacy { struct S; }\n#define TWICE(x) x x\nTWICE(M)\n\
         namespace legacy { struct S { int v; }; }\n\
         int main() { return legacy::S{0}.v; }\n";
    let nested = "#define B(N) namespace legacy::a { int g(); } namespace N { int z(); }\n\
         B(legacy)\nnamespace legacy::a { int g() { return 1; } }\n\
         int main() { return legacy::a::g() - 1; }\n";
    let one = "#define M namespace legacy { int f(); }\nM\n\
         int main() { return legacy::f() - 3; }\n";
    let other = [("b.cpp", "namespace legacy { int f() { return 3; } }\n")];
    for standard in STANDARDS {
        let only_e = ("refusal_free", 1, 1, "} namespace acme { struct E { int e; }; }");
        both_at(standard, "later-instantiation", instantiated, &[], "", only_e);
        both_at(standard, "later-definition", twice, &[], "", ("base_verified", 0, 1, ""));
        both_at(standard, "later-nested", nested, &[], "", ("base_verified", 0, 2, ""));
        both_at(standard, "later-in-a-file", one, &other, "", ("base_verified", 0, 1, ""));
    }
}

/// The report counts an invocation by where it is written. `M` is one token
/// that opens a root block and one that opens `other::legacy`.
#[test]
fn wp594_one_invocation_is_counted_once() {
    let macros = "#define M namespace legacy { inline int g() { return 1; } }\n\
         #define TWICE(x) x namespace other { x }\n";
    let user = "int main() { return legacy::g() - other::legacy::g(); }\n";
    for standard in STANDARDS {
        for (name, uses, count) in
            [("one", "TWICE(M)", 1), ("two-on-a-line", "TWICE(M) namespace q { M }", 2)]
        {
            let main = format!("{macros}{uses}\n{user}");
            let tag = format!("wp594-count-{name}-{standard}");
            let run = migrate_at(standard, &tag, &main, &[], "", LADDERS, None);
            ends(&tag, &run, ("base_verified", 0, 1, ""));
            let ladders = get_field(&rows(&run.summary, "rounds")[0], "site_ladders").unwrap();
            let [body] = rows(ladders, "macro_definitions") else { panic!("{tag}: {ladders:?}") };
            assert_eq!(get_str(body, "name"), Some("M"), "{tag}");
            assert_eq!(get_u64(body, "owned_invocations"), Some(count), "{tag}: {body:?}");
        }
    }
}

const DECLARED: &str = "#pragma once\nnamespace legacy { struct A { int x; }; int f(); \
     template <class T> int t(T) { return 2; } }\n";

/// The invocation also writes text at file scope. That is in no opening,
/// although it has the range of one, so its declarator changes and it moves.
#[test]
fn wp594_text_at_file_scope_beside_an_opening() {
    let main = |body: &str| {
        format!("#include \"h.h\"\n#define B {body}\nB\nint main() {{ return legacy::f() - 3; }}\n")
    };
    let empty = main("namespace legacy { } int legacy::f() { return 3; }");
    let member = main(
        "namespace legacy { int g(); } template int legacy::t<int>(int); int legacy::f() { return 3; }",
    );
    let header = [("h.h", DECLARED)];
    for standard in STANDARDS {
        for (name, main, plain, moved) in [
            (
                "empty",
                &empty,
                (2, 1),
                (3, "+#define B namespace acme { } int acme::f() { return 3; }"),
            ),
            (
                "member",
                &member,
                (1, 3),
                (
                    4,
                    "+#define B namespace acme { int g(); } template int acme::t<int>(int); \
                     int acme::f() { return 3; }",
                ),
            ),
        ] {
            let tag = format!("wp594-file-scope-{name}-{standard}-plain");
            let run = migrate_at(standard, &tag, main, &header, "", &[], None);
            let line = "+namespace acme { struct A { int x; }; }";
            ends(&tag, &run, ("refusal_free", plain.0, plain.1, line));
            let tag = format!("wp594-file-scope-{name}-{standard}-ladders");
            let run = migrate_at(standard, &tag, main, &header, "", LADDERS, None);
            ends(&tag, &run, ("refusal_free", moved.0, 0, moved.1));
        }
    }
}

/// The invocation is in a file included in an opening. What it writes beside
/// `a` belongs to that opening, at the `#include`, and not to `a`.
#[test]
fn wp594_text_beside_an_opening_in_an_included_file() {
    let main = "namespace legacy { template <class T> int t(T) { return 2; } }\n\
         namespace legacy {\n#include \"x.h\"\n}\nint main() { return legacy::k() - 3; }\n";
    let header = "#define B namespace a { } template int t<int>(int); int k() { return 3; }\nB\n";
    for standard in STANDARDS {
        for (mode, options) in MODES {
            let tag = format!("wp594-beside-included-{standard}-{mode}");
            let run = migrate_at(standard, &tag, main, &[("x.h", header)], "", options, None);
            ends(&tag, &run, ("refusal_free", 2, 0, "+namespace acme {\n #include \"x.h\""));
        }
    }
}

/// A limit, with ladders only. The declarator at file scope is spelled by a
/// macro argument, which no ladder edits, so verify rejects the unit that reads
/// it and nothing of that unit's own files moves. An opening beside it, however
/// it is spelled, changes nothing: `alone` has the same result. The last program
/// ended with `fold_error` while the specialisation was taken for a member of
/// the opening. Without ladders only what the declarator names stays, and what
/// the macro body declares.
#[test]
fn wp594_an_argument_that_names_a_declarator_at_file_scope() {
    let header = [("h.h", DECLARED)];
    let f = "int N::f() { return 3; }";
    let instantiation = "namespace legacy { int g(); } template int N::t<int>(int);";
    let specialisation =
        "namespace legacy { int g(); } template <> int N::t<char>(char) { return 7; }";
    let without_f = "+namespace acme { struct A { int x; }; }";
    let without_t = "+namespace acme { struct A { int x; }; int f(); }";
    for standard in STANDARDS {
        for (name, body, value, stayers, site, line) in [
            ("beside", format!("namespace N {{ }} {f}"), "f() - 3", 1, "crossing", without_f),
            ("spelled", format!("namespace legacy {{ }} {f}"), "f() - 3", 1, "crossing", without_f),
            ("alone", f.into(), "f() - 3", 1, "crossing", without_f),
            ("instantiation", instantiation.into(), "t(1L) - 2", 2, "macro_body", without_t),
            ("specialisation", specialisation.into(), "t('c') - 7", 3, "macro_body", without_t),
        ] {
            let main = format!(
                "#include \"h.h\"\n#define B(N) {body}\nB(legacy)\n\
                 int main() {{ return legacy::{value}; }}\n"
            );
            let tag = format!("wp594-argument-{name}-{standard}-plain");
            let run = migrate_at(standard, &tag, &main, &header, "", &[], None);
            ends(&tag, &run, ("refusal_free", 2, stayers, line));
            assert_eq!(sites(&run, site), Some(1), "{tag}: {:?}", run.summary);
            let tag = format!("wp594-argument-{name}-{standard}-ladders");
            let run = migrate_at(standard, &tag, &main, &header, "", LADDERS, None);
            ends(&tag, &run, ("base_verified", 0, 2 + stayers, ""));
            let kept = kept(&run);
            assert!(kept.iter().all(|&(_, rule)| rule == REJECTED), "{tag}: {kept:?}");
        }
    }
}

/// How far that limit reaches. Verify rejects `m.cpp`. The files only it reads
/// keep their text, and where that is not enough, because `S` is declared in a
/// header `b.cpp` reads too, so do all the files it reads. `b.cpp` is withdrawn
/// when a declaration of the namespace in it uses what stays. The files it reads
/// stay then, which `m.cpp` need not read. Without ladders none of this happens.
#[test]
fn wp594_the_reach_of_an_argument_that_names_a_declarator() {
    const CASCADE: &str = "S8:withdrawal_cascade";
    let k = ("k.h", "#pragma once\nnamespace legacy { inline int k() { return 4; } }\n");
    let class = ("s.h", "#pragma once\nnamespace legacy { struct S { int v; int m(); }; }\n");
    let of_f = "namespace legacy { int f(); }\n#define B(N) namespace legacy { } int N::f() { return 3; }\nB(legacy)\n";
    let of_m = "#include \"s.h\"\n#define B(N) namespace legacy { } int N::S::m() { return v; }\nB(legacy)\n";
    let (f_and_k, m_and_k) =
        (format!("#include \"k.h\"\n{of_f}"), format!("#include \"k.h\"\n{of_m}"));
    let user = |between: &str| {
        format!(
            "#include \"k.h\"\nnamespace legacy {{ int f(); {between}int z() {{ return 0; }} }}\n\
             int main() {{ return legacy::f() + legacy::k() + legacy::z() - 7; }}\n"
        )
    };
    let own = user("} namespace legacy { ");
    let of_class = |z: &str, value: &str| {
        format!(
            "#include \"s.h\"\n#include \"k.h\"\nnamespace legacy {{ {z} }}\n\
             int main() {{ return {value} + legacy::k() - 7; }}\n"
        )
    };
    let uses = of_class("int z(S s) { return s.m(); }", "legacy::z(legacy::S{3})");
    let reads = of_class("int z() { return 3; }", "legacy::z()");
    let (f, z, k_stays) = (("legacy::f()", REJECTED), "legacy::z()", ("legacy::k()", REJECTED));
    let s = ("legacy::S", REJECTED);
    for standard in STANDARDS {
        for (name, main, extra, plain, stays) in [
            ("own-opening", of_f, vec![k, ("b.cpp", &own)], 1, vec![f]),
            // `z` shares the opening that declares `f`.
            ("shared-opening", of_f, vec![k, ("b.cpp", &user(""))], 1, vec![f, (z, REJECTED)]),
            ("header-of-both", &f_and_k, vec![k, ("b.cpp", &own)], 1, vec![f]),
            ("declared-in-one", &m_and_k, vec![class, k, ("b.cpp", &reads)], 1, vec![s, k_stays]),
            ("reads", of_m, vec![class, k, ("b.cpp", &reads)], 1, vec![s]),
            (
                "uses",
                of_m,
                vec![class, k, ("b.cpp", &uses)],
                2,
                vec![s, ("legacy::k()", CASCADE), ("legacy::z(legacy::S)", CASCADE)],
            ),
        ] {
            let tag = format!("wp594-reach-{name}-{standard}-plain");
            let run = migrate_at(standard, &tag, main, &extra, "", &[], None);
            let line = "+namespace acme { inline int k() { return 4; } }";
            ends(&tag, &run, ("refusal_free", 3 - plain, plain, line));
            let tag = format!("wp594-reach-{name}-{standard}-ladders");
            let run = migrate_at(standard, &tag, main, &extra, "", LADDERS, None);
            assert_eq!(kept(&run), stays, "{tag}: {:?}", run.summary);
            let movers = 3 - stays.len();
            let (stop, line) = match (movers, name) {
                (0, _) => ("base_verified", ""),
                (_, "declared-in-one") => {
                    ("refusal_free", "namespace acme { int z() { return 3; } }")
                }
                _ => ("refusal_free", line),
            };
            ends(&tag, &run, (stop, movers, stays.len(), line));
        }
    }
}

/// The limit goes on through a connected program. `n.cpp` uses `k`, which stays
/// because `b.cpp` uses `S`, so `n.cpp` is withdrawn too and `p`, which only it
/// reads, stays: nothing is published. 7 of the 8 units moved while `m` was
/// taken for a member of the opening. When `n.cpp` only reads the header of `k`
/// its own units move.
#[test]
fn wp594_the_reach_goes_on_through_a_third_unit() {
    let main = "#include \"s.h\"\n#define B(N) namespace legacy { } int N::S::m() { return v; }\nB(legacy)\n\
         namespace legacy { int w() { return 0; } }\n";
    let user = "#include \"s.h\"\n#include \"k.h\"\nnamespace legacy { int z(S s) { return s.m(); } }\n\
         int main() { return legacy::z(legacy::S{3}) + legacy::k() - 7; }\n";
    for standard in STANDARDS {
        for (name, value, stop, movers, line) in [
            ("uses", "p() + k()", "base_verified", 0, ""),
            ("reads", "p()", "refusal_free", 2, "+namespace acme { inline int p() { return 4; } }"),
        ] {
            let third = format!(
                "#include \"k.h\"\n#include \"p.h\"\nnamespace legacy {{ int y() {{ return {value}; }} }}\n"
            );
            let extra = [
                (
                    "s.h",
                    "#pragma once\nnamespace legacy { struct S { int v; int m(); }; struct Q { int q; }; }\n",
                ),
                (
                    "k.h",
                    "#pragma once\nnamespace legacy { inline int k() { return 4; } struct T { int v = 0; }; }\n",
                ),
                ("p.h", "#pragma once\nnamespace legacy { inline int p() { return 4; } }\n"),
                ("b.cpp", user),
                ("n.cpp", third.as_str()),
            ];
            let tag = format!("wp594-third-{name}-{standard}-plain");
            let run = migrate_at(standard, &tag, main, &extra, "", &[], None);
            let plain = "+namespace acme { inline int p() { return 4; } }";
            ends(&tag, &run, ("refusal_free", 6, 2, plain));
            let tag = format!("wp594-third-{name}-{standard}-ladders");
            let run = migrate_at(standard, &tag, main, &extra, "", LADDERS, None);
            ends(&tag, &run, (stop, movers, 8 - movers, line));
            let rejected: Vec<_> = kept(&run).into_iter().filter(|&(_, r)| r == REJECTED).collect();
            assert_eq!(
                rejected,
                ["legacy::Q", "legacy::S", "legacy::w()"].map(|n| (n, REJECTED)),
                "{tag}: {:?}",
                kept(&run)
            );
        }
    }
}

/// `h(A)` stays in the last opening, whose text is also a string, while `A` and
/// the generic `h` can move. `c` would then call the generic one and return 2.
/// Verify does not accept the image, so with ladders nothing is published. The
/// last program has the same without a macro. Without the string or the policy
/// all of it moves.
#[test]
fn wp594_a_kept_overload_beside_a_unit_of_one_opening() {
    let types = "namespace legacy { struct A { int x; }; }\n\
         namespace legacy { template <class T> int h(T) { return 2; } }\n";
    let main = "template <class T> int c(T a) { return h(a); }\n\
         int main() { return c(legacy::A{1}); }\n";
    let program = |first: &str, linkage: &str| {
        format!(
            "{WRAP}{types}#define BOTH {first}{linkage}int h(A); }} \
             WRAP(namespace legacy {{ {linkage}int h(A) {{ return 1; }} }})\nBOTH\n{main}"
        )
    };
    let z = "namespace legacy { struct Z { int q; }; ";
    let three = format!("{z}}} namespace legacy {{ ");
    let plain = format!("{types}namespace legacy {{ int h(A) {{ return 1; }} }}\n{main}");
    let stay = "stay legacy::h(legacy::A)\n";
    for standard in STANDARDS {
        for (name, main, policy) in [
            ("two", program(z, ""), ""),
            ("c-linkage", program(z, "extern \"C\" "), ""),
            ("three", program(&three, ""), ""),
            ("no-other-unit", program("namespace legacy { ", ""), ""),
            ("no-macro", plain.clone(), stay),
        ] {
            let tag = format!("wp594-overload-{name}-{standard}");
            let run = migrate_at(standard, &tag, &main, &[], policy, LADDERS, None);
            run.withheld(&tag);
            assert_eq!(run.code, 1, "{tag}");
        }
        let tag = format!("wp594-overload-free-{standard}");
        let run = migrate_at(standard, &tag, &plain, &[], "", LADDERS, None);
        ends(&tag, &run, ("refusal_free", 3, 0, "+namespace acme { int h(A) { return 1; } }"));
        assert_eq!(run.code, 1, "{tag}");
    }
}

/// What a run does today, not what it should do. A stay by a macro argument
/// keeps the first two openings, and one of them has a using-directive. With
/// ladders the published image is right, but a separate `slip verify` of it
/// has one stale row: the declared set says nothing of the directive.
#[test]
fn wp594_a_directive_in_an_opening_named_by_an_argument() {
    let main = "#define B(N1) namespace legacy { namespace q2 { inline int dr() { return 5; } } } \
         namespace N1 { using namespace q2; inline int gr() { return dr(); } }\n\
         B(legacy)\nnamespace legacy { inline int w() { return 5; } }\n\
         int main() { return legacy::gr() - legacy::w(); }\n";
    for standard in STANDARDS {
        for ((mode, options), stayers, verdict, stale) in [
            (MODES[0], 3, "verified", &[][..]),
            (MODES[1], 2, "not_verified", &["legacy::(unnamed)"][..]),
        ] {
            let tag = format!("wp594-directive-{standard}-{mode}");
            let run = migrate_at(standard, &tag, main, &[], "", options, None);
            let line = "+namespace acme { inline int w() { return 5; } }";
            ends(&tag, &run, ("refusal_free", 1, stayers, line));
            let report = verify_whole_image(&run.root, "store");
            assert_eq!(get_str(&report, "verdict"), Some(verdict), "{tag}: {report:?}");
            let groups = rows(get_field(&report, "agreement").unwrap(), "stale");
            let names: Vec<_> = groups
                .iter()
                .flat_map(|group| rows(group, "entities"))
                .map(|entity| get_str(entity, "name").unwrap())
                .collect();
            assert_eq!(names, stale, "{tag}: {report:?}");
        }
    }
}
