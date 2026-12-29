//! The facts of the fresh-name rule from the front end's records
//! (`spec/landed/verify/WP-948.md`), over the image of a rename of `A` to
//! `B`. Work package WP-948.

use slip_kiln::fresh_name::{Rename, facts};
use slip_kiln::snippet::{Extra, Parsed, Snippet, parse_with, parse_with_tables};
use slip_model::fresh_name::{FreshCondition, FreshName, FreshState};

/// The facts of `text`, in which each `B` marked as `B$` is a token of the
/// rename (the `$` is taken out).
fn facts_with(text: &str, std: &str, extra: &Extra<'_>) -> FreshName {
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
        facts(p.unit(), &Rename { was: "A", now: "B", wrote: &written })
    })
    .unwrap()
}

fn of(text: &str) -> FreshName {
    facts_with(text, "c++20", &Extra::default())
}

/// The condition fails for `why`, first at `line:column`.
#[track_caller]
fn fails(c: &FreshCondition, why: &str, name: &str, (line, column): (u64, u64)) {
    assert_eq!(c.state, FreshState::Fails, "{c:?}");
    assert_eq!((c.why.as_str(), c.name.as_str()), (why, name), "{c:?}");
    assert_eq!((c.line, c.column), (line, column), "{c:?}");
}

/// N1, N2 and the records hold; N3 is not known at this pin.
#[track_caller]
fn free(f: &FreshName) {
    assert!(f.n1.is_held() && f.n2.is_held() && f.records.is_held(), "{f:#?}");
}

#[test]
fn wp948_n3_is_unknown_without_the_front_ends_table() {
    let f = of("namespace n { int B$(); }\nint x = n::B$();\n");
    free(&f);
    assert_eq!(f.n3.state, FreshState::Unknown, "{f:#?}");
    assert!(!f.is_held());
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
        let rename = Rename { was, now, wrote: &|_, _, _| false };
        parse_with_tables(&snippet, &Extra::default(), |p| facts(p.unit(), &rename)).unwrap()
    };
    let f = named("A", "B2");
    fails(&f.n1, "a written name is no token of the rename", "B2", (2, 5));
    // An operand of the paste.
    let f = named("B", "C");
    fails(&f.records, "a macro pastes the name to another token", "B", (2, 9));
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
    let f = of("#define S(x) #x\nint B$();\nconst char *s = S(A);\n");
    fails(&f.records, "a macro makes a string of the name", "A", (3, 19));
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
        facts(p.unit(), &Rename { was: "A", now: "B", wrote: &|_, _, _| true })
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
