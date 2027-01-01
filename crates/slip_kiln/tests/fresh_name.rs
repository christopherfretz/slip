//! The facts of the fresh-name rule from the front end's records
//! (`spec/landed/verify/WP-948.md`), over the image of a rename of `A` to
//! `B`. Work package WP-948.

use slip_kiln::fresh_name::{Rename, facts};
use slip_kiln::snippet::{Extra, Parsed, Snippet, parse_with, parse_with_tables};
use slip_model::fresh_name::{FreshCondition, FreshName, FreshState};

/// The facts of `text`, in which each `B` marked as `B$` is a token of the
/// rename (the `$` is taken out).
fn facts_with(text: &str, std: &str, extra: &Extra<'_>) -> FreshName {
    facts_of(text, std, extra, false)
}

/// The same for the rename of a namespace (WP-998).
fn of_namespace(text: &str) -> FreshName {
    facts_of(text, "c++20", &Extra::default(), true)
}

fn facts_of(text: &str, std: &str, extra: &Extra<'_>, namespace: bool) -> FreshName {
    let (mut clean, mut wrote) = (String::new(), Vec::new());
    for part in text.split_inclusive('$') {
        clean.push_str(part.trim_end_matches('$'));
        if part.ends_with('$') {
            let hi = clean.len() as u64;
            wrote.push((hi - 1, hi));
        }
    }
    let files = [("t.cpp", clean.as_str())];
    let snippet = Snippet { files: &files, main: "t.cpp", include: &[], std };
    parse_with_tables(&snippet, extra, |p: &Parsed<'_>| {
        let written = |_: &[u8], lo: u64, hi: u64| wrote.contains(&(lo, hi));
        facts(p.unit(), &Rename { was: "A", now: "B", namespace, wrote: &written })
    })
    .unwrap()
}

fn of(text: &str) -> FreshName {
    facts_with(text, "c++20", &Extra::default())
}

/// The facts of the last of `files` for a rename of `was` to `now` that wrote
/// no token; the headers are in `inc`, a directory of the search path.
fn named(files: &[(&str, &str)], was: &str, now: &str, extra: &Extra<'_>) -> FreshName {
    let main = files.last().unwrap().0;
    let snippet = Snippet { files, main, include: &["inc"], std: "c++20" };
    let rename = Rename { was, now, namespace: false, wrote: &|_, _, _| false };
    parse_with_tables(&snippet, extra, |p| facts(p.unit(), &rename)).unwrap()
}

/// The condition fails for `why`, first at `line:column`.
#[track_caller]
fn fails(c: &FreshCondition, why: &str, name: &str, (line, column): (u64, u64)) {
    assert_eq!(c.state, FreshState::Fails, "{c:?}");
    assert_eq!((c.why.as_str(), c.name.as_str()), (why, name), "{c:?}");
    assert_eq!((c.line, c.column), (line, column), "{c:?}");
}

/// N1, N2 and the records hold.
#[track_caller]
fn free(f: &FreshName) {
    assert!(f.n1.is_held() && f.n2.is_held() && f.records.is_held(), "{f:#?}");
}

#[test]
fn wp957_n3_holds_for_names_that_the_front_ends_table_does_not_have() {
    let f = of("namespace n { int B$(); }\nint x = n::B$();\n");
    free(&f);
    assert_eq!(f.n3, FreshCondition::holds());
}

/// The table is asked for both names, under the options of the parse.
#[test]
fn wp957_n3_a_name_with_a_fixed_meaning() {
    let n3 = |was: &str, now: &str, std: &str| {
        let files = [("t.cpp", "int x;\n")];
        let snippet = Snippet { files: &files, main: "t.cpp", include: &[], std };
        let rename = Rename { was, now, namespace: false, wrote: &|_, _, _| false };
        parse_with_tables(&snippet, &Extra::default(), |p| facts(p.unit(), &rename)).unwrap().n3
    };
    let why = "the front end has a fixed meaning for it: ";
    for (was, now, name, class) in [
        ("first", "begin", "begin", "TokenLess(RangeBegin)"),
        ("begin", "first", "begin", "TokenLess(RangeBegin)"),
        ("run", "main", "main", "SpecialDeclaration"),
        ("run", "int", "int", "Keyword"),
    ] {
        let c = n3(was, now, "c++20");
        assert_eq!((c.state, c.name.as_str()), (FreshState::Fails, name), "{c:?}");
        assert!(c.why.starts_with(why) && c.why.contains(class), "{c:?}");
    }
    assert_eq!(n3("run", "import", "c++20").state, FreshState::Fails);
    assert!(n3("run", "import", "c++17").is_held());
    // A spelling that is no identifier is not asked, and a fixed meaning of
    // the other name still decides.
    for (was, now, name) in [("operator+", "plus", "operator+"), ("run", "", "")] {
        let c = n3(was, now, "c++20");
        assert_eq!((c.state, c.name.as_str()), (FreshState::Unknown, name), "{c:?}");
    }
    assert_eq!(n3("operator+", "begin", "c++20").state, FreshState::Fails);
}

/// The kind is the front end's record of the entity that has the new name.
/// A class with a conversion to it is no conversion function.
#[test]
fn limit_wp957_an_operator_is_not_released_at_this_pin() {
    let extra = Extra { args: &["-Wno-user-defined-literals"], ..Extra::default() };
    let f = facts_with("int operator\"\" B$(unsigned long long);\n", "c++20", &extra);
    free(&f);
    assert_eq!(f.n3.state, FreshState::Unknown, "{f:#?}");
    assert_eq!(f.n3.why, "the front end's table is not asked about an operator or a conversion");
    let f = of("struct B$ {};\nstruct C { operator B$(); };\nB$ b = C();\n");
    free(&f);
    assert!(f.n3.is_held(), "{f:#?}");
}

/// The limit is of a rename TO the name of an operator. In a rename FROM one,
/// what still has the old name is not the renamed entity.
#[test]
fn wp957_n3_the_operator_limit_is_of_the_new_name_only() {
    let extra = Extra { args: &["-Wno-user-defined-literals"], ..Extra::default() };
    let n3 = |text: &str| facts_with(text, "c++20", &extra).n3;
    let to = n3("namespace n { int operator\"\" B$(unsigned long long); }\nint A();\n");
    assert_eq!(to.state, FreshState::Unknown, "{to:?}");
    let from = n3("namespace n { int operator\"\" A(unsigned long long); }\nint B$();\n");
    assert_eq!(from, FreshCondition::holds());
}

#[test]
fn wp948_n1_a_written_name_that_is_no_token_of_the_rename() {
    let f = of("namespace n { int B$(); }\nnamespace m { int B; }\n");
    fails(&f.n1, "a written name is no token of the rename", "B", (2, 19));
    assert!(f.n2.is_held() && f.records.is_held(), "{f:#?}");
}

#[test]
fn wp948_n1_a_pasted_name() {
    let text = "#define CAT(a, b) a##b\nint CAT(B, 2);\n";
    let files = [("t.cpp", text)];
    let snippet = Snippet { files: &files, main: "t.cpp", include: &[], std: "c++20" };
    let named = |was: &str, now: &str| {
        let rename = Rename { was, now, namespace: false, wrote: &|_, _, _| false };
        parse_with_tables(&snippet, &Extra::default(), |p| facts(p.unit(), &rename)).unwrap()
    };
    let f = named("A", "B2");
    fails(&f.n1, "a written name is no token of the rename", "B2", (2, 5));
    // An operand of the paste: the token made is neither name.
    let f = named("B", "C");
    free(&f);
    assert_eq!((f.stringized, f.pasted), (0, 1), "{f:#?}");
}

#[test]
fn wp948_n2_references_and_declarations_outside_templates() {
    free(&of("namespace m { int A(); }\nnamespace n { int B$(); }\nint x = m::A() + n::B$();\n"));
    // A constructor, a destructor, a conversion to it and its injected name.
    free(&of("struct A { A(); ~A(); };\nstruct C { operator A(); };\n\
              struct D : A { A *p; };\nnamespace n { int B$(); }\n"));
}

#[test]
fn wp948_n2_a_dependent_name() {
    let f = of("namespace n { struct S {}; int B$(S); }\n\
                template <class T> int g(T t) { return A(t); }\n");
    fails(&f.n2, "a dependent name", "A", (2, 40));
    let f = of("struct B$ {};\ntemplate <class T> typename T::A g(T);\n");
    fails(&f.n2, "a dependent name", "A", (2, 32));
}

/// The rename wrote the token, for the instances that found its entity.
#[test]
fn wp948_n2_a_dependent_token_of_the_rename() {
    let f = of("namespace n { struct S {}; int B$(S); }\n\
                template <class T> int g(T t) { return B$(t); }\nint x = g(n::S{});\n");
    assert!(f.n1.is_held() && f.records.is_held(), "{f:#?}");
    fails(&f.n2, "a dependent name", "B", (2, 40));
}

#[test]
fn wp948_n2_a_dependent_name_in_a_pattern_that_a_requirement_completes() {
    let f = of("template <class T> struct W { using X = decltype(A(T())); };\n\
                template <class T> concept C = requires { sizeof(W<T>); };\nint B$();\n");
    fails(&f.n2, "a dependent name", "A", (1, 50));
}

#[test]
fn wp948_n2_a_declaration_in_a_template() {
    let f = of("int B$();\ntemplate <class T> struct W { friend void A(W) {} };\n");
    fails(&f.n2, "a declaration in a template", "A", (2, 43));
}

#[test]
fn wp948_records_a_macro_of_the_name() {
    let f = of("#define B 1\n#undef B\nint x;\n");
    fails(&f.records, "a macro has the name", "B", (1, 1));
    let f = of("int B$();\n#ifdef B\n#endif\n");
    fails(&f.records, "a directive names it", "B", (2, 8));
    let f = of("int B$();\n#if defined(A)\n#endif\n");
    fails(&f.records, "a directive names it", "A", (2, 13));
    let extra = Extra { defines: &["A=1"], ..Extra::default() };
    let f = facts_with("int B$();\n", "c++20", &extra);
    fails(&f.records, "a macro has the name", "A", (1, 1));
}

#[test]
fn wp948_records_a_pragma_a_label_and_a_string() {
    let f = of("int B$();\n#pragma weak A\n");
    assert_eq!((f.records.state, f.records.line), (FreshState::Fails, 2), "{f:#?}");
    let f = of("int B$();\n_Pragma(\"weak A\")\n");
    assert_eq!(f.records.state, FreshState::Fails, "{f:#?}");
    let f = of("int B$();\nvoid g() { goto A; A:; }\n");
    fails(&f.records, "a label has the name", "A", (2, 17));
    // A string is no word for a lookup.
    let f = of("#define S(x) #x\nint B$();\nconst char *s = S(A);\n");
    free(&f);
    assert_eq!((f.stringized, f.pasted), (1, 0), "{f:#?}");
}

#[test]
fn wp948_records_a_symbol_name() {
    let f = of("extern \"C\" int B$();\n");
    fails(&f.records, "the entity has C language linkage", "B", (1, 16));
    let f = of("int B$() __asm__(\"s\");\n");
    fails(&f.records, "the entity has an asm label", "B", (1, 5));
    let f = of("int B$();\nextern \"C\" int t() { return 0; }\n\
                int u() __attribute__((alias(\"t\")));\n");
    assert_eq!(f.records.why, "an alias attribute names a symbol", "{f:#?}");
    let f = of("int B$();\nextern \"C\" int (*r())() { return nullptr; }\n\
                int u() __attribute__((ifunc(\"r\")));\n");
    assert_eq!(f.records.why, "an ifunc attribute names a symbol", "{f:#?}");
    let f = of("int B$();\nstatic int w() __attribute__((weakref(\"t\")));\n");
    assert_eq!(f.records.why, "a weakref attribute names a symbol", "{f:#?}");
}

#[test]
fn wp948_records_a_unit_the_rule_does_not_cover() {
    let f = of("int B$();\nint x = y;\n");
    assert_eq!(f.records.why, "the unit has an error", "{f:#?}");
    let f = facts_with("int B$();\n", "c++26", &Extra::default());
    assert_eq!(f.records.why, "the unit's language is not C++ below C++26", "{f:#?}");
    // Without the tables nothing holds by default.
    let files = [("t.cpp", "int x;\n")];
    let snippet = Snippet { files: &files, main: "t.cpp", include: &[], std: "c++20" };
    let f = parse_with(&snippet, &Extra::default(), |p| {
        facts(p.unit(), &Rename { was: "A", now: "B", namespace: false, wrote: &|_, _, _| true })
    })
    .unwrap();
    assert_eq!(f.records.state, FreshState::Fails, "{f:#?}");
}

#[test]
fn wp948_a_name_that_no_parser_receives() {
    let f = of("int B$();\n// A B\n#if 0\nint B;\n#endif\n");
    free(&f);
    assert_eq!((f.skipped_group, f.unexpanded_body, f.dropped_argument), (1, 0, 0), "{f:#?}");
    let f = of("int B$();\n#define M A + B\n");
    free(&f);
    assert_eq!((f.skipped_group, f.unexpanded_body, f.dropped_argument), (0, 2, 0), "{f:#?}");
    let f = of("int B$();\n#define NONE(x)\nNONE(A)\n");
    free(&f);
    assert_eq!((f.skipped_group, f.unexpanded_body, f.dropped_argument), (0, 0, 1), "{f:#?}");
    // The same body, expanded.
    let f = of("int B$();\nint A;\n#define M A\nint x = M;\nnamespace m { int B; }\n");
    assert!(f.n2.is_held() && f.records.is_held(), "{f:#?}");
    assert_eq!(f.unexpanded_body, 0, "{f:#?}");
}

/// The header name of an inclusion is a file's name, whatever letters it has.
#[test]
fn wp948_a_header_name_that_has_the_letters_is_no_use_of_the_name() {
    let header = ("inc/sys/TargetOptions.h", "#pragma once\nstruct Of;\n");
    let next = ("inc/next.h", "#include_next <sys/TargetOptions.h>\n");
    for text in [
        "#include \"sys/TargetOptions.h\"\n",
        "#include <sys/TargetOptions.h>\n",
        "#import <sys/TargetOptions.h>\n",
        "#include \"inc/next.h\"\n",
        "#if __has_include(\"sys/TargetOptions.h\")\n#endif\n",
        "#if __has_include(<sys/TargetOptions.h>)\n#endif\n",
        "#if __has_include(<no/TargetOptions.h>)\n#include <no/TargetOptions.h>\n#endif\n",
        // Made by a macro.
        "#define H \"sys/TargetOptions.h\"\n#include H\n",
        "#define H <sys/TargetOptions.h>\n#include H\n",
        "#define IN(x) <sys/x>\n#include IN(TargetOptions.h)\n",
        "#define HAS __has_include(<sys/TargetOptions.h>)\n#if HAS\n#endif\n",
        "#define HAS(x) __has_include(x)\n#if HAS(<sys/TargetOptions.h>)\n#endif\n",
        // A line marker has a file's name too.
        "#line 7 \"TargetOptions.h\"\n",
        "# 7 \"TargetOptions.h\"\n",
        // In a group that is skipped.
        "#if 0\n#include \"sys/TargetOptions.h\"\n#endif\n",
    ] {
        let files = [header, next, ("t.cpp", text)];
        free(&named(&files, "TargetOptions", "Options", &Extra::default()));
        free(&named(&files, "Other", "TargetOptions", &Extra::default()));
        // Letters of a name.
        free(&named(&files, "Target", "Options", &Extra::default()));
    }
}

/// Beside a header name, a directive's words are what they were.
#[test]
fn wp948_records_a_directive_beside_a_header_name() {
    let header = ("inc/A.h", "");
    for (text, place) in [
        ("#include \"A.h\"\n#if defined(A)\n#endif\n", (2, 13)),
        ("#if __has_include(\"A.h\") && defined(A)\n#endif\n", (1, 37)),
        ("#if __has_include(<A.h>) && A\n#endif\n", (1, 29)),
        ("#include \"A.h\"\n#ifndef A\n#endif\n", (2, 9)),
        ("#include \"A.h\"\n#pragma weak A\n", (2, 14)),
    ] {
        let f = named(&[header, ("t.cpp", text)], "A", "B", &Extra::default());
        fails(&f.records, "a directive names it", "A", place);
    }
}

#[test]
fn wp948_records_the_string_of_a_pragma() {
    for (text, place) in [
        ("#pragma push_macro(\"A\")\n", (1, 20)),
        ("_Pragma(\"push_macro(\\\"A\\\")\")\n", (1, 9)),
        ("#define P _Pragma(\"weak A\")\nP\n", (1, 19)),
        ("#define P(x) _Pragma(x)\nP(\"weak A\")\n", (2, 3)),
    ] {
        fails(&of(text).records, "a directive names it", "A", place);
    }
    // No directive has it.
    free(&of("const char *s = \"A\";\nstatic_assert(true, \"B\");\n"));
}

/// The record has no row for a directive that is neither an inclusion, a
/// condition nor a line marker, so its string counts as a pragma's.
#[test]
fn limit_wp948_the_string_of_a_warning_counts_as_a_pragmas() {
    let f = of("#warning \"A\"\n");
    fails(&f.records, "a directive names it", "A", (1, 10));
}

/// The body of a macro of the command line is written in no file.
#[test]
fn wp948_n2_a_dependent_call_through_a_command_line_macro() {
    let text = "namespace n { struct S {}; int B$(S); }\n\
                template <class T> int g(T t) { return HOOK(t); }\nint x = g(n::S{});\n";
    let hook = |defines| facts_with(text, "c++20", &Extra { defines, ..Extra::default() });
    let f = hook(&["HOOK=A"]);
    assert_eq!((f.n2.state, f.n2.why.as_str()), (FreshState::Fails, "a dependent name"), "{f:#?}");
    assert_eq!((f.n2.name.as_str(), f.n2.file.as_slice()), ("A", &b"<built-in>"[..]), "{f:#?}");
    // Through a second macro, in either order.
    for defines in [&["HOOK=IN", "IN=A"], &["IN=A", "HOOK=IN"]] {
        assert_eq!(hook(defines).n2.why, "a dependent name");
    }
    // Another name.
    let f = hook(&["HOOK=other"]);
    assert_eq!(f.n1, FreshCondition::holds(), "{f:#?}");
}

#[test]
fn wp948_a_command_line_macro_with_the_name() {
    let with = |text: &str, defines: &[&str]| {
        facts_with(text, "c++20", &Extra { defines, ..Extra::default() })
    };
    // N1: an unedited B.
    let f = with("int B$();\nnamespace m { int NAME; }\n", &["NAME=B"]);
    assert_eq!(f.n1.why, "a written name is no token of the rename", "{f:#?}");
    // A reference to a recorded entity, in a body as in a file.
    free(&with("int B$();\nint A;\nint x = NAME;\n", &["NAME=A"]));
    // A directive and a body that nothing expands.
    let f = with("int B$();\n#if ON\n#endif\n", &["ON=A"]);
    assert_eq!(f.records.why, "a directive names it", "{f:#?}");
    let f = with("int B$();\nON\n", &["ON=_Pragma(\"weak A\")"]);
    assert_eq!(f.records.why, "a directive names it", "{f:#?}");
    let f = with("int B$();\n", &["NEVER=A+B"]);
    free(&f);
    assert_eq!(f.unexpanded_body, 2, "{f:#?}");
    // A header of the command line.
    let extra = Extra { defines: &["H=\"inc/A.h\""], ..Extra::default() };
    free(&named(&[("inc/A.h", ""), ("t.cpp", "#include H\n")], "A", "B", &extra));
}

/// The parameter of a macro is looked up in its definition alone.
#[test]
fn wp948_a_macro_parameter_of_the_name_is_no_macro_of_it() {
    for text in [
        "int B$();\n#define W(A) A + 1\nint x = W(2);\n",
        "int B$();\n#define W(B, y) B + y\nint x = W(2, 1);\n",
        "int B$();\n#define W(A) #A\nconst char *x = W(2);\n",
        "int B$();\n#define W(A) x##A\nint W(2);\n",
        "int B$();\n#define W(A...) A\nint x = W(2);\n",
        "int B$();\n#define W(A, B) A\n",
    ] {
        let f = of(text);
        free(&f);
        assert_eq!(f.unexpanded_body, 0, "{f:#?}");
    }
    // The macro itself, and a use of the name in the body of another one.
    let f = of("int B$();\n#define A(A) A\n");
    fails(&f.records, "a macro has the name", "A", (2, 1));
    let f = of("int B$();\n#define W(A) A\n#define S(x) x##_y\nint S(A);\n");
    free(&f);
    assert_eq!(f.pasted, 1, "{f:#?}");
}

/// `W(B)` was `f(B)`: the rename's token is now the parameter.
#[test]
fn wp948_n1_a_macro_parameter_that_takes_a_token_of_the_rename() {
    let f = of("int g(int);\n#define W(B) B$(B)\nint x = W(g)(1);\n");
    fails(&f.n1, "a macro's parameter takes a token of the rename", "B", (2, 14));
}

/// A test macro prints what it is given: the text has the old name in both
/// images, and the name itself is delivered and judged as any other.
#[test]
fn wp970_a_string_of_an_argument_with_the_old_name() {
    let f = of("#define CHECK(x) check(x, #x)\nint check(int, const char *);\n\
                namespace m { int A(); }\nint B$();\nint x = CHECK(m::A());\n");
    free(&f);
    assert_eq!((f.stringized, f.pasted), (1, 0), "{f:#?}");
    let f = of("#define CHECK(x) check(x, #x)\nint check(int, const char *);\n\
                int B$();\ntemplate <class T> int g(T t) { return CHECK(A(t)); }\n");
    fails(&f.n2, "a dependent name", "A", (4, 46));
    assert!(f.records.is_held(), "{f:#?}");
}

const PASTED: &str = "a macro pastes the name to another token";
const INTO: &str = "a macro pastes the name into the old or the new name";

/// What the rename wrote: a string changes by its own text alone, a paste
/// makes another token than in the source.
#[test]
fn wp970_an_operand_that_the_rename_wrote() {
    let f = of("#define CHECK(x) check(x, #x)\nint check(int, const char *);\n\
                int B$();\nint x = CHECK(B$());\n");
    free(&f);
    assert_eq!((f.stringized, f.pasted), (1, 0), "{f:#?}");
    let f = of("#define REG(x) int reg_##x = x()\nint B$();\nREG(B$);\n");
    fails(&f.records, PASTED, "B", (3, 5));
    assert_eq!(f.pasted, 0, "{f:#?}");
}

/// The tokens a paste makes are followed to the last one.
#[test]
fn wp970_a_paste_of_a_paste() {
    let head = "#define C2(a, b) a##b\n#define C1(a, b) C2(a, b)\n#define S2(x) #x\n\
                #define S1(x) S2(x)\n";
    let with = |line: &str, was: &str, now: &str| {
        let text = format!("{head}{line}\n");
        named(&[("t.cpp", &text)], was, now, &Extra::default())
    };
    for (line, counts) in [
        ("int C1(C2(x_, A), _y);", (0, 1)),
        ("int C1(C1(C2(A, _), _), _);", (0, 1)),
        ("const char *s = S1(C2(A, _B));", (0, 1)),
        ("const char *s = S2(C2(A, _));", (1, 0)),
        // A string that a paste gives a prefix.
        ("const wchar_t *s = C1(L, S2(A));", (1, 0)),
        // The argument is dropped before a paste, or a condition reads the token.
        ("#define NONE(x)\nNONE(C2(A, _))", (0, 0)),
        ("#if C2(A, _)\n#endif", (0, 1)),
    ] {
        let f = with(line, "A", "B");
        free(&f);
        assert_eq!((f.stringized, f.pasted), counts, "{line} {f:#?}");
    }
    // Into the new name, in one step and in two; and into the old one.
    let at = |f: &FreshName| f.records.column;
    let f = with("int C2(A, 2);", "A", "A2");
    fails(&f.records, INTO, "A", (5, 8));
    let f = with("int C1(C2(A, 2), 3);", "A", "A23");
    fails(&f.records, INTO, "A", (5, 11));
    let f = with("int C2(A, 2);", "A2", "A");
    assert_eq!((f.records.why.as_str(), at(&f)), (INTO, 8), "{f:#?}");
    // Through the new name to a third.
    let f = with("int C1(C2(A, 2), 3);", "A", "A2");
    fails(&f.records, INTO, "A", (5, 11));
    // Made and printed: the parser receives no name.
    let f = with("const char *s = S1(C2(A, 2));", "A", "A2");
    fails(&f.records, INTO, "A", (5, 23));
}

/// One use of a macro's body is inert and another is not.
#[test]
fn wp970_each_use_of_a_body_counts() {
    let f = named(
        &[("t.cpp", "#define P(x) A##x\nint P(_a);\nint P(_b);\n")],
        "A",
        "A_b",
        &Extra::default(),
    );
    fails(&f.records, INTO, "A", (1, 14));
    // One written token of two uses counts once.
    let f = of("int B$();\n#define P(x) A##x\nint P(_a);\nint P(_b);\n");
    free(&f);
    assert_eq!((f.stringized, f.pasted), (0, 1), "{f:#?}");
}

/// A string that a directive reads is words of the directive. That of an
/// inclusion names a file.
#[test]
fn wp970_a_made_string_that_a_directive_reads() {
    let why = "a directive names it";
    for (text, place) in [
        ("#define DO(x) _Pragma(#x)\nDO(weak A)\n", (2, 9)),
        // The prefix makes another string of it.
        ("#define DO(x) _Pragma(L ## #x)\nDO(weak A)\n", (2, 9)),
        ("#define DO(x) _Pragma(#x)\n#define ON(x) DO(x)\nON(push_macro(\"_\") A)\n", (3, 20)),
        // The string is made of what a paste made.
        (
            "#define C(a, b) a##b\n#define DO(x) _Pragma(#x)\n#define ON(x) DO(x)\n\
             ON(weak C(A, _x))\n",
            (4, 11),
        ),
    ] {
        fails(&of(text).records, why, "A", place);
    }
    let header = ("inc/A", "");
    let text = "#define S(x) #x\n#include S(A)\n";
    let f = named(&[header, ("t.cpp", text)], "A", "B", &Extra::default());
    free(&f);
}

/// A string that a macro made is the text of an asm label or of an asm: it is
/// found by its value, as one written in the source.
#[test]
fn wp970_a_made_string_that_names_a_symbol() {
    const WHY: &str = "an asm label or the text of an asm names it";
    let s = "#define S(x) #x\nint B$();\n";
    for text in [
        "int x() __asm__(S(A));",
        "int x() __asm__(\"_ZN1n1\" S(A) \"Ev\");",
        "int x() __asm__(\"_\" S(A));",
        "__asm__(\".set x, \" S(A));",
        "void g() { __asm__(\"call \" S(A)); }",
        "void g() { __asm__(\"call \" S(A) \"@PLT\" : : ); }",
        // Written in the source, with a string elsewhere.
        "const char *s = S(A); int x() __asm__(\"A\");",
        "const char *s = S(A); int x() __asm__(\"B\");",
        "const char *s = S(A); __asm__(\".set x, $A\");",
        "int S2_ = sizeof(S(A)); template <class T> void g() { __asm__(\"call A\"); }",
    ] {
        let f = of(&format!("{s}{text}\n"));
        assert_eq!((f.records.why.as_str(), f.records.line), (WHY, 3), "{text} {f:#?}");
    }
    // Other words, and a section.
    for text in [
        "const char *s = S(A); int x() __asm__(\"xA\"); int y() __asm__(\"A_y\");",
        "const char *s = S(A); int x() __asm__(\"_Z2ABv\"); __asm__(\".set x, 0xA0\");",
        "__attribute__((section(S(A)))) int x;",
    ] {
        free(&of(&format!("{s}{text}\n")));
    }
    // With no operand of the name the text is not asked: a limit of the rename
    // before this rule (`known_wrong_wp961_a_rename_of_a_variable_…`).
    free(&of("int B$();\nint x() __asm__(\"A\");\n"));
}

#[test]
fn wp948_n2_a_member_of_a_partial_specialization() {
    let f = of("int B$();\ntemplate <class T> struct W {};\n\
                template <class T> struct W<T *> { int A; };\n");
    fails(&f.n2, "a declaration in a template", "A", (3, 40));
    let f = of("int B$();\ntemplate <class T> int v = 0;\n\
                template <class T> int v<T *> = [] { int A = 1; return A; }();\n");
    assert_eq!(f.n2.why, "a declaration in a template", "{f:#?}");
}

#[test]
fn wp948_records_a_label_without_a_goto() {
    let f = of("int B$();\nvoid g() { A:; }\n");
    fails(&f.records, "a label has the name", "A", (2, 12));
}

/// One program for each kind of template, parameter and context.
#[test]
fn wp948_n2_every_declaration_in_a_template() {
    for text in [
        "template <class T> struct A;",
        "template <class T> int A(T);",
        "template <class T> int A = 0;",
        "template <class T> using A = T *;",
        "template <class T> concept A = true;",
        "template <class A> struct W;",
        "template <int A> struct W;",
        "template <template <class> class A> struct W;",
        "template <class T> struct W { int A; };",
        "template <class T> struct W { struct I { enum { A }; }; };",
        "template <class T> void g() { int A; }",
        "template <class T> struct W { void g(); }; template <class T> void W<T>::g() { int A; }",
        // Its context is the namespace, its lexical context the template.
        "template <class T> struct W { friend int A(int) { return 0; } };",
        "template <class T> struct W { friend struct A; };",
    ] {
        let f = of(&format!("int B$();\n{text}\n"));
        assert_eq!(f.n2.why, "a declaration in a template", "{text} {f:#?}");
        assert_eq!(f.n2.name, "A", "{text}");
    }
    // An explicit specialization is no template.
    free(&of("int B$();\ntemplate <class T> struct W;\ntemplate <> struct W<int> { int A; };\n"));
}

#[test]
fn wp948_n2_a_name_without_an_entity() {
    // An error of the unit fails `records` alone.
    let f = of("int B$();\nint x = A;\n");
    fails(&f.n2, "a name without a recorded entity", "A", (2, 9));
    let f = of("int B$();\nvoid A(int);\nvoid A(long);\nvoid g() { A(nullptr); }\n");
    fails(&f.n2, "a name without a recorded entity", "A", (4, 12));
}

/// A member of the current instantiation: recorded with its entity, and
/// another specialization can have another one.
#[test]
fn wp948_n2_a_name_that_would_be_dependent() {
    for text in [
        "template <class T> struct W {\n int B$; int g() { return B$; } };",
        "template <class T> struct W {\n int B$; int g() { return this->B$; } };",
        "template <class T> struct W {\n int B$; W() : B$(0) {} };",
    ] {
        let f = of(text);
        assert_eq!((f.n2.why.as_str(), f.n2.line), ("a dependent name", 2), "{text} {f:#?}");
    }
}

#[test]
fn wp948_records_a_pasted_name_in_a_directive() {
    let text = "#define CAT(a, b) a##b\n#if CAT(B, 2)\n#endif\n";
    let f = named(&[("t.cpp", text)], "A", "B2", &Extra::default());
    fails(&f.records, "a macro pastes the name", "B2", (2, 5));
}

/// The one identifier of a replacement list that no expansion copies and that
/// is no parameter.
#[test]
fn wp948_records_a_word_without_a_fate() {
    let text = "#define V(x, ...) x __VA_OPT__(+ 1)\nint x = V(1, 2);\n";
    let f = named(&[("t.cpp", text)], "__VA_OPT__", "B", &Extra::default());
    let why = "the preprocessing record does not say what became of the name";
    fails(&f.records, why, "__VA_OPT__", (1, 21));
}

#[test]
fn wp948_records_an_asm_label_on_a_redeclaration() {
    let f = of("int f0() __asm__(\"s\");\nint B$();\n");
    free(&f);
    for text in ["int B$();\nint B$() __asm__(\"s\");\n", "int B$() __asm__(\"s\");\nint B$();\n"] {
        let f = of(text);
        assert_eq!(f.records.why, "the entity has an asm label", "{f:#?}");
    }
}

/// A lambda in a template's initializer, default argument or constraint has
/// the namespace for its context, and a function type's parameter has none.
#[test]
fn wp948_n2_a_declaration_in_a_lambda_of_a_template() {
    for text in [
        "template <class T> int v = [] { int A = 1; return A; }();",
        "template <class T> int v = 0; template <class T> int v<T *> = [] { int A = 1; return A; }();",
        "template <class T> struct W { int m = [] { int A = 1; return A; }(); };",
        "template <class T> struct W { static inline int m = [] { int A = 1; return A; }(); };",
        "template <class T> void g(int = [] { int A = 1; return A; }());",
        "template <class T, int N = [] { int A = 1; return A; }()> struct W;",
        "template <class T> concept C = [] { int A = 1; return A; }();",
        "template <class T> using X = decltype([] { int A = 1; return A; }());",
        "template <class T> void g() requires ([] { int A = 1; return A; }() == 1);",
        "template <class T> void g() noexcept([] { int A = 1; return A; }());",
        "template <class T> auto g() -> decltype([] { int A = 1; return A; }());",
        "template <class T> int v = [] { struct L { int A; }; return 0; }();",
        "template <class T> int v = [](int A) { return A; }(1);",
        "auto l = []<class T>(T) { int A = 1; return A; };",
        "auto l = [](auto x) { int A = 1; return A; };",
        "auto l = [](auto A) { return A; };",
        "void g(auto A);",
        "template <class T> struct W { struct I; }; template <class T> struct W<T>::I { int A; };",
        "template <class T> struct W { static int s; }; template <class T> int W<T>::s = [] { int A = 1; return A; }();",
        "template <class T> void g(int A);",
        "template <class T> using X = int (*)(int A);",
        "template <class T> int v = sizeof(int (*)(int A));",
        // The parameter that makes it a template comes after the lambda.
        "void g(int = [] { int A = 1; return A; }(), auto x = 1);",
    ] {
        let f = of(&format!("int B$();\n{text}\n"));
        let column = u64::try_from(1 + text.find('A').unwrap()).unwrap();
        fails(&f.n2, "a declaration in a template", "A", (2, column));
    }
    // In no template.
    free(&of(
        "int B$();\nint v = [](int A) { return A; }(1);\nauto l = [] { int A = 1; return A; };\n",
    ));
}

/// `spec/landed/edits/WP-998.md` §7: no dependent name is a namespace, and
/// what is declared in a template is none.
#[test]
fn wp998_n2_of_a_namespace() {
    for text in [
        "template <class T> int g(T t) { return A(t); }\n",
        "template <class T> typename T::A g(T t) { t.A(); }\n",
        "template <class T> struct D : T::A { using T::A; };\n",
        "template <class T> struct W { friend void A(W) {} };\n",
        "template <class T> struct W { int A; int g() { return A + this->A; } };\n",
        "template <class A> void g(A a);\n",
        "int A(); int x = A();\n",
    ] {
        let text = format!("namespace n {{ namespace B$ {{ int w(); }} }}\n{text}");
        free(&of_namespace(&text));
    }
}

#[test]
fn wp998_n2_of_a_namespace_that_does_not_hold() {
    // The new name, as for every rename.
    let f = of_namespace(
        "namespace n { namespace B$ {} struct S {}; int B(S); }\n\
         template <class T> int g(T t) { return B(t); }\n",
    );
    fails(&f.n2, "a dependent name", "B", (2, 40));
    // A name that the tables take for no entity and for no dependent name.
    let f = of_namespace("namespace n { namespace B$ {} }\nint x = A;\n");
    assert_eq!(f.n2.state, FreshState::Unknown, "{f:#?}");
    assert_eq!(f.n2.why, "a name without a recorded entity", "{f:#?}");
    assert_eq!((f.n2.name.as_str(), f.n2.line, f.n2.column), ("A", 2, 9), "{f:#?}");
}

/// Every feature test of the front end whose operand names no entity
/// (`spec/landed/verify/WP-1079.md` §2).
const FEATURE_TESTS: [&str; 16] = [
    "__has_attribute",
    "__has_cpp_attribute",
    "__has_declspec_attribute",
    "__has_builtin",
    "__has_constexpr_builtin",
    "__has_feature",
    "__has_extension",
    "__is_identifier",
    "__is_target_arch",
    "__is_target_vendor",
    "__is_target_os",
    "__is_target_environment",
    "__is_target_variant_os",
    "__is_target_variant_environment",
    "__building_module",
    // The same question in a line of code.
    "int v = __has_attribute",
];

#[test]
fn wp1079_the_operand_of_a_feature_test_is_no_use_of_the_name() {
    for (name, was, now) in [("A", "A", "B"), ("B", "A", "B")] {
        for test in FEATURE_TESTS {
            let text = if test.starts_with("int") {
                format!("{test}({name});\n")
            } else {
                format!("#if {test}({name})\n#endif\n")
            };
            let f = named(&[("t.cpp", &text)], was, now, &Extra::default());
            free(&f);
            assert_eq!(f.feature_test, 1, "{text} {f:#?}");
        }
    }
    // A scope and an attribute: each word is the operand's.
    for (operand, count) in [("gnu::A", 1), ("A::packed", 1), ("A::A", 2), ("A::B", 2)] {
        let f = of(&format!("#if __has_cpp_attribute({operand})\n#endif\n"));
        free(&f);
        assert_eq!(f.feature_test, count, "{operand} {f:#?}");
    }
    // A string has no word of the unit, and is not counted.
    let f = of("#if __has_warning(\"-WA\")\n#endif\n");
    free(&f);
    assert_eq!(f.feature_test, 0, "{f:#?}");
}

/// The operand reaches the test through macros: the record has the way.
#[test]
fn wp1079_an_operand_that_macros_carry() {
    for text in [
        "#define ATTR A\n#if __has_attribute(ATTR)\n#endif\n",
        "#define ATTR gnu::A\n#if __has_cpp_attribute(ATTR)\n#endif\n",
        "#define IN A\n#define ATTR IN\n#if __has_attribute(ATTR)\n#endif\n",
        "#define ID(x) x\n#if __has_attribute(ID(A))\n#endif\n",
        "#define ID(x) x\n#define ATTR A\n#if __has_attribute(ID(ATTR))\n#endif\n",
        "#define HAS __has_attribute(A)\n#if HAS\n#endif\n",
        "#define HAS(x) __has_attribute(x)\n#if HAS(A)\n#endif\n",
        "#define IN(x) __has_attribute(x)\n#define HAS(x) IN(x)\n#if HAS(A)\n#endif\n",
        "#define ATTR A\n#define HAS __has_attribute(ATTR)\n#if HAS\n#endif\n",
        "#define ATTR A\n#define HAS(x) __has_attribute(x)\n#if HAS(ATTR)\n#endif\n",
    ] {
        let f = of(text);
        free(&f);
        assert_eq!(f.feature_test, 1, "{text} {f:#?}");
    }
    // `ATTR` is the operand itself: the body is never read.
    let f = of("#define ATTR A\n#if __has_builtin(ATTR)\n#endif\n");
    free(&f);
    assert_eq!((f.feature_test, f.unexpanded_body), (0, 1), "{f:#?}");
}

/// What a directive reads beside a feature test is what it was, also when one
/// macro carries both.
#[test]
fn wp1079_a_directive_beside_a_feature_test() {
    for (text, place) in [
        ("#if __has_attribute(A) && defined(A)\n#endif\n", (1, 35)),
        ("#if __has_attribute(A) && A\n#endif\n", (1, 27)),
        ("#if defined(A) || __has_attribute(A)\n#endif\n", (1, 13)),
        ("#define M A\n#if __has_attribute(unused) && M\n#endif\n", (1, 11)),
        ("#define M(x) (__has_attribute(unused) && x)\n#if M(A)\n#endif\n", (2, 7)),
        ("#define U unused\n#define M(x) (__has_attribute(U) && x)\n#if M(A)\n#endif\n", (3, 7)),
        ("#define M A\n#if __has_attribute(M) && M\n#endif\n", (1, 11)),
        ("#ifdef A\n#endif\n", (1, 8)),
        ("#pragma weak A\n", (1, 14)),
    ] {
        fails(&of(text).records, "a directive names it", "A", place);
    }
}

/// The parameters of `__has_embed` are no feature's name and no header's.
#[test]
fn wp1079_another_operand_of_a_builtin_still_fails() {
    let text = "#if __has_embed(\"e.bin\" if_empty(A))\n#endif\n";
    let f = named(&[("inc/e.bin", "x"), ("t.cpp", text)], "A", "B", &Extra::default());
    fails(&f.records, "the preprocessor consumed the name", "A", (1, 34));
    assert_eq!(f.feature_test, 0, "{f:#?}");
}

/// The same, with the name carried there by a macro: the record names the
/// directive, and `__has_embed` is a query but no feature test.
#[test]
fn wp1079_a_macro_in_a_parameter_of_has_embed() {
    let text = "#define M A\n#if __has_embed(\"e.bin\" if_empty(M))\n#endif\n";
    let f = named(&[("inc/e.bin", "x"), ("t.cpp", text)], "A", "B", &Extra::default());
    fails(&f.records, "a directive names it", "A", (1, 11));
}

/// A macro is an operand only between the test's name and its `)`: one before
/// the name is what the directive reads.
#[test]
fn wp1079_a_macro_before_a_feature_test() {
    let f = of("#define M A\n#if M || __has_attribute(unused)\n#endif\n");
    fails(&f.records, "a directive names it", "A", (1, 11));
}

/// A token that the rename wrote makes the test another question.
#[test]
fn wp1079_an_operand_that_the_rename_wrote() {
    for (text, place) in [
        ("#define OPEN(n) namespace n { int v = __has_attribute(n); }\nOPEN(B$)\n", (2, 6)),
        ("#define N B$\nnamespace N {}\n#if __has_attribute(N)\n#endif\n", (1, 11)),
    ] {
        let f = of_namespace(text);
        fails(&f.records, "a feature test asks for a token of the rename", "B", place);
        assert_eq!(f.feature_test, 0, "{f:#?}");
    }
}

/// Two operands that the rule does not take: the record has no fate for a word
/// that a macro puts into a feature test outside a directive, and a word made
/// by `##` is a pasted name.
#[test]
fn limit_wp1079_an_operand_that_still_fails() {
    let untold = "the preprocessing record does not say what became of the name";
    let f = of("#define ATTR A\nint v = __has_attribute(ATTR);\n");
    fails(&f.records, untold, "A", (1, 14));
    let text = "#define CAT(x, y) x##y\n#if __has_attribute(CAT(A, 1))\n#endif\n";
    let f = named(&[("t.cpp", text)], "A1", "B", &Extra::default());
    fails(&f.records, "a macro pastes the name", "A1", (2, 21));
}

/// A macro makes the test's name: the record names the directive that has the
/// operand, not the test.
#[test]
fn limit_wp1079_an_operand_of_a_test_whose_name_a_macro_makes() {
    let f = of("#define H __has_attribute\n#if H(A)\n#endif\n");
    fails(&f.records, "a directive names it", "A", (2, 7));
    assert_eq!(f.feature_test, 0, "{f:#?}");
}

/// The same test name outside a directive: the record has no fate for the operand.
#[test]
fn limit_wp1079_an_operand_of_a_made_test_name_outside_a_directive() {
    let f = of("#define H __has_attribute\nint v = H(A);\n");
    let untold = "the preprocessing record does not say what became of the name";
    fails(&f.records, untold, "A", (2, 11));
    assert_eq!(f.feature_test, 0, "{f:#?}");
}

/// A macro makes the operand of a test that is written in the argument of
/// another macro: the record has no fate for the word.
#[test]
fn limit_wp1079_a_made_operand_of_a_test_in_an_argument() {
    let untold = "the preprocessing record does not say what became of the name";
    let f = of("#define W(x) x\n#define ATTR A\n#if W(__has_attribute(ATTR))\n#endif\n");
    fails(&f.records, untold, "A", (2, 14));
    assert_eq!(f.feature_test, 0, "{f:#?}");
}
