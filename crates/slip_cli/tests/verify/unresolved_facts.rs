//! What could not be resolved is a fact of the unit (`docs/wp/WP-616.md`,
//! `spec/digest.md` §10, `spec/digest-kinds.md` §§10.1 and 11.2): a unit
//! that holds an exception specification no use needed, or an attribute an
//! explicit specialisation has from its primary template, is compared. Each
//! program is moved twice: as `right`, where the move changes names only, and
//! as `wrong`, where one call finds another function after it.

use super::{assert_verdict, groups, wp261_run};

const STDS: [&str; 3] = ["-std=c++17", "-std=c++20", "-std=c++23"];

/// Before the move `f(E{}, 0)` finds the template only. After it, it finds
/// the function too.
const HEAD: &str = "namespace acme { struct E {}; template <class T> char f(const T &, ...); }\n\
    namespace legacy { int f(const acme::E &, int); }\nusing acme::E;\n\
    template <class T> struct Z { ~Z() noexcept(sizeof(f(T{}, 0)) == 1) {} };\n\
    struct M { ~M() {} };\n";
/// `acme` holds these in both images.
const RULE: &str = "relocate legacy => :: acme\nexisting acme::E\n\
    existing template <class> char acme::f(const type-parameter-0-0 &, ...)";
/// 7 before the move and 50 after it.
const VALUE: &str = "(sizeof(f(E{}, 0)) == 1 ? 7 : 50)";
const IN_TEMPLATE: &str = "(sizeof(f(T{}, 0)) == 1 ? 7 : 50)";

/// The groups of the moved program, the same at every standard.
fn findings(name: &str, pre: &str) -> Vec<(String, String)> {
    let post = pre.replace("namespace legacy", "namespace acme");
    let mut all = STDS.map(|std| {
        let at = format!("wp616-{name}-{}", &std[8..]);
        let (out, report) = wp261_run(&at, &[("m.cpp", pre, &post)], &[("m.cpp", std)], RULE, None);
        let found = groups(&report);
        assert_verdict(&out, &report, if found.is_empty() { "verified" } else { "not_verified" });
        found
    });
    all[0].sort();
    for i in 1..all.len() {
        all[i].sort();
        assert_eq!(all[0], all[i], "{name}: {} and {}", STDS[0], STDS[i]);
    }
    std::mem::take(&mut all[0])
}

/// Moves `program`, where `@` is the value and `%` the value in a template.
/// The wrong image has exactly the rows `expected`, each definite. The right
/// twin has the same text and declares another name in `legacy`.
fn check(name: &str, program: &str, expected: &[(&str, &str)]) {
    let wrong = format!("{HEAD}{}\n", program.replace('@', VALUE).replace('%', IN_TEMPLATE));
    let right = wrong.replace("int f(const acme::E &, int);", "int k(const acme::E &, int);");
    let found = findings(&format!("{name}-right"), &right);
    assert!(found.is_empty(), "{name}: {found:?}");
    let found = findings(name, &wrong);
    let found: Vec<_> = found.iter().map(|(k, n)| (k.as_str(), n.as_str())).collect();
    assert_eq!(found, expected, "{name}");
}

const G: (&str, &str) = ("changed", "g()");
const G_OPERANDS: (&str, &str) = ("derived_changed", "g()::<operands>");
const Z_SPEC: (&str, &str) = ("derived_changed", "Z<acme::E>::~Z()::<exception_spec>");
const Z_OPERANDS: (&str, &str) =
    ("derived_changed", "Z<acme::E>::~Z()::<exception_spec>::<operands>");
const H_BODY: (&str, &str) = ("derived_changed", "h<acme::E>(acme::E)::<definition>");

#[test]
fn a_destructor_no_use_needed_leaves_its_function_compared() {
    let local = |rest: &str| format!("int g() {{ struct L {{ M m; ~L() = default; }}; {rest} }}");
    check("unused", &local("return @;"), &[G]);
    check("pointer", &local("L *p = nullptr; return p ? 0 : @;"), &[G]);
    check("trivially-copied", &local("L *p = nullptr; (void)sizeof(*p); return @;"), &[G]);
    check(
        "lambda",
        "int g() { return [] { struct L { M m; ~L() = default; }; return @; }(); }",
        &[G],
    );
    check(
        "nested",
        "int g() { struct O { struct L { M m; ~L() = default; }; int go() { return @; } }; \
         return O{}.go(); }",
        &[G],
    );
    check(
        "allocated",
        "int g() { struct L { M m; L() {} ~L() = default; }; return new L ? @ : 0; }",
        &[G],
    );
}

#[test]
fn a_destructor_no_use_needed_in_an_instantiation() {
    check(
        "template",
        "template <class T> int h(T) { struct L { M m; ~L() = default; }; return %; }\n\
         int g() { return h(E{}); }",
        &[H_BODY],
    );
}

/// What reads the specification itself writes what it read.
#[test]
fn a_changed_specification_is_seen_where_it_is_read() {
    let local = |rest: &str| {
        format!("int g() {{ struct L {{ Z<E> z; ~L() = default; }}; L *p = nullptr; {rest} }}")
    };
    // Kiln answers the trait and leaves the specification deferred.
    check(
        "trait",
        &local("return __is_nothrow_destructible(L) && !p ? 7 : 50;"),
        &[G, Z_SPEC, Z_OPERANDS],
    );
    check("operator", &local("return noexcept(p->~L()) ? 7 : 50;"), &[G, Z_SPEC, Z_OPERANDS]);
    check("delete", &local("return noexcept(delete p) ? 7 : 50;"), &[G, Z_SPEC, Z_OPERANDS]);
}

/// The specification no use needed is another one after the move. The row is
/// at what it is computed from: the destructor of a member or a base, or the
/// type of the member. Every program returns 7 in both images.
#[test]
fn a_deferred_specification_that_differs_has_a_row_at_its_source() {
    let s = "struct S { ~S() noexcept(sizeof(f(E{}, 0)) == 1) {} };\n";
    let g =
        |class: &str| format!("int g() {{ struct L{class}; L *p = nullptr; return p ? 1 : 7; }}");
    let of_s = [
        ("derived_changed", "S::~S()::<exception_spec>"),
        ("derived_changed", "S::~S()::<exception_spec>::<operands>"),
    ];
    for (name, class) in [
        ("source-member", " { S s; ~L() = default; }"),
        ("source-base", " : S { ~L() = default; }"),
        ("source-virtual-base", " : virtual S { ~L() = default; }"),
        ("source-array", " { S s[2]; ~L() = default; }"),
    ] {
        check(name, &format!("{s}{}", g(class)), &of_s);
    }
    check(
        "source-nested",
        &format!("{s}struct W {{ S s; ~W() = default; }};\n{}", g(" { W w; ~L() = default; }")),
        &of_s,
    );
    check(
        "source-local",
        "int g() { struct S { ~S() noexcept(sizeof(f(E{}, 0)) == 1) {} }; \
         struct L { S s; ~L() = default; }; L *p = nullptr; return p ? 1 : 7; }",
        &[G, G_OPERANDS],
    );
    check(
        "source-type",
        &format!(
            "struct A {{ ~A() {{}} }}; struct B {{ ~B() noexcept(false) {{}} }};\n\
             template <bool> struct C {{ using type = A; }};\n\
             template <> struct C<false> {{ using type = B; }};\n{}",
            g(" { C<sizeof(f(E{}, 0)) == 1>::type s; ~L() = default; }")
        ),
        &[G, G_OPERANDS],
    );
}

/// Where the member's own specification is instantiated for no use either,
/// neither image holds a specification to compare: the units are equal, as
/// for a class at namespace scope. A program that reads it has a row.
#[test]
fn a_specification_nothing_reads_is_compared_where_it_is_read() {
    let class = "struct L { Z<E> z; ~L() = default; };";
    let unread = "L *p = nullptr; return p ? 1 : 7;";
    let read = "L *p = nullptr; return noexcept(p->~L()) ? 7 : 50;";
    check("unread", &format!("int g() {{ {class} {unread} }}"), &[]);
    check("unread-namespace", &format!("{class}\nint g() {{ {unread} }}"), &[]);
    check("read", &format!("int g() {{ {class} {read} }}"), &[G, Z_SPEC, Z_OPERANDS]);
    let l = ("derived_changed", "L::~L()::<exception_spec>");
    check("read-namespace", &format!("{class}\nint g() {{ {read} }}"), &[G, l, Z_SPEC, Z_OPERANDS]);
}

/// The specification is needed in one image only.
#[test]
fn a_destructor_needed_on_one_side_only() {
    let unused = "int g() { struct L { M m; ~L() = default; }; \
        return noexcept(static_cast<L *>(nullptr)) ? 1 : 0; }\n";
    let needed = unused.replace("static_cast<L *>(nullptr)", "static_cast<L *>(nullptr)->~L()");
    for (name, pre, post) in [("after", unused, &*needed), ("before", &*needed, unused)] {
        for std in STDS {
            let at = format!("wp616-one-side-{name}-{}", &std[8..]);
            let pre = format!("{HEAD}{pre}");
            let post = format!("{HEAD}{post}").replace("namespace legacy", "namespace acme");
            let (out, report) =
                wp261_run(&at, &[("m.cpp", &pre, &post)], &[("m.cpp", std)], RULE, None);
            assert_verdict(&out, &report, "not_verified");
            let mut found = groups(&report);
            found.sort();
            let found: Vec<_> = found.iter().map(|(k, n)| (k.as_str(), n.as_str())).collect();
            assert_eq!(found, [G, G_OPERANDS], "{at}");
        }
    }
}

#[test]
fn an_inherited_attribute_leaves_its_specialisation_compared() {
    let of = |attribute: &str| {
        format!(
            "template <class T> {attribute} int h(T) {{ return 0; }}\n\
             template <> int h<int>(int) {{ return @; }}\nint g() {{ return h(1); }}"
        )
    };
    let h = ("changed", "h<int>(int)");
    check("nodiscard", &of("[[nodiscard]]"), &[h]);
    check("deprecated", &of("[[deprecated(\"old\")]]"), &[h]);
    check("aligned", &of("__attribute__((aligned(16)))"), &[h]);
    check("cold", &of("__attribute__((cold, noinline))"), &[h]);
    check(
        "member",
        "struct K { template <class T> [[nodiscard]] static int h(T) { return 0; } };\n\
         template <> int K::h<int>(int) { return @; }\nint g() { return K::h(1); }",
        &[("changed", "K::h<int>(int)")],
    );
    check(
        "redeclared",
        "template <class T> [[nodiscard]] int h(T);\ntemplate <> int h<int>(int);\n\
         template <> int h<int>(int) { return @; }\nint g() { return h(1); }",
        &[h],
    );
    check(
        "parameter",
        "template <class T> int h(T *p __attribute__((nonnull))) { return p ? 0 : 1; }\n\
         template <> int h<int>(int *p) { return p ? @ : 0; }\nint g() { int x = 0; return h(&x); }",
        &[("changed", "h<int>(int *)")],
    );
}

/// The specialisation's own copy of the operand names another function.
#[test]
fn an_inherited_attribute_with_another_operand() {
    check(
        "operand",
        "template <class T> __attribute__((aligned(sizeof(f(T{}, 0)) == 1 ? 16 : 4096)))\n\
         int h(T) { return 0; }\ntemplate <> int h<E>(E) { return 1; }\n\
         int g() { return (unsigned long)(int (*)(E))h<E> & 4095 ? 7 : 50; }",
        &[("changed", "h<acme::E>(acme::E)")],
    );
}
