//! KNOWN WRONG until WP-611. A defaulted comparison of a local class calls the
//! comparison of each member, and no record says which function that is. A stay
//! can part the two: a function stays because of a macro, the `operator==` that
//! its local class uses moves, and the comparison takes another one. Verify
//! accepts that image: 4 before the edits, 44 after them.
//!
//! No condition on a stay is to make up for it. With WP-611 the image is
//! rejected and the operator stays too: each test is then to say so, and
//! nothing is published, except for the unrelated file in the header's test.
use super::wp571_split::{migrate_at, migrate_values};
use super::wp636_stays::{causes, same_value, values};

const SIZES: &str = "#pragma once
namespace legacy { struct B { char c[4]; }; }
namespace acme { struct B { char c[5]; }; }
#define SIZE() ((int)sizeof(B))
";
/// The operator that is right, and a template that takes what it misses.
const EQUAL: &str = "#include \"dep/dep.h\"
namespace ext { struct G { int v; }; }
template <class T> bool operator==(const T &, const T &) { return true; }
namespace legacy { inline bool operator==(const ext::G &a, const ext::G &b) { return a.v == b.v; } }
";
const LOCAL: &str = "struct L { ext::G g; bool operator==(const L &) const = default; };";
const CALL: &str = "int main() { return legacy::f(); }\n";

/// The unit `stays`, and the image that is published returns 40 more.
fn known_wrong(tag: &str, main: &str, extra: &[(&str, &str)], stays: &str, value: i32) {
    for standard in ["c++20", "c++23"] {
        let tag = format!("wp636-comparison-{tag}-{standard}");
        let extra: Vec<_> = extra.iter().copied().chain([("dep/dep.h", SIZES)]).collect();
        let (run, _) =
            migrate_values(standard, &tag, main, &extra, "", &["--judged-control"], None);
        assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
        assert_eq!(causes(&run.root, &run.summary), [stays], "{tag}");
        values(standard, &run.root, &run.summary, [value, value + 40]);
    }
}

fn function(local: &str, compare: &str) -> String {
    format!("namespace legacy {{ int f() {{ {local} return SIZE() + ({compare}); }} }}\n")
}

const F: &str = "finding: legacy::f()";

#[test]
fn wp636_known_wrong_a_defaulted_equality() {
    let main = [EQUAL, &function(LOCAL, "L{{1}} == L{{2}} ? 40 : 0"), CALL].concat();
    known_wrong("equal", &main, &[], F, 4);
}

#[test]
fn wp636_known_wrong_a_defaulted_equality_used_for_an_inequality() {
    let main = [EQUAL, &function(LOCAL, "L{{1}} != L{{2}} ? 0 : 40"), CALL].concat();
    known_wrong("unequal", &main, &[], F, 4);
}

#[test]
fn wp636_known_wrong_a_defaulted_three_way_comparison() {
    let main = "#include <compare>
#include \"dep/dep.h\"
namespace ext { struct G { int v; }; }
using Order = std::strong_ordering;
template <class T> Order operator<=>(const T &, const T &) { return Order::equal; }
namespace legacy { inline Order operator<=>(const ext::G &a, const ext::G &b) { return a.v <=> b.v; } }
";
    let local = "struct L { ext::G g; Order operator<=>(const L &) const = default; };";
    let main = [main, &function(local, "L{{1}} < L{{2}} ? 0 : 40"), CALL].concat();
    known_wrong("order", &main, &[], F, 4);
}

/// The defaulted `<=>` has a written result type, so it calls `==` and `<`.
#[test]
fn wp636_known_wrong_a_three_way_comparison_made_of_two_operators() {
    let less = "#include <compare>
template <class T> bool operator<(const T &, const T &) { return false; }
namespace legacy { inline bool operator<(const ext::G &a, const ext::G &b) { return a.v < b.v; } }
";
    let local =
        "struct L { ext::G g; std::weak_ordering operator<=>(const L &) const = default; };";
    let main = [EQUAL, less, &function(local, "L{{1}} < L{{2}} ? 0 : 40"), CALL].concat();
    known_wrong("two-operators", &main, &[], F, 4);
}

#[test]
fn wp636_known_wrong_a_defaulted_equality_of_a_base_and_of_an_array() {
    let base = "struct A { ext::G g; bool operator==(const A &) const = default; };
struct L : A { bool operator==(const L &) const = default; };";
    let array = "struct L { ext::G g[1]; bool operator==(const L &) const = default; };";
    for (name, local) in [("base", base), ("array", array)] {
        let main = [EQUAL, &function(local, "L{{1}} == L{{2}} ? 40 : 0"), CALL].concat();
        known_wrong(name, &main, &[], F, 4);
    }
}

#[test]
fn wp636_known_wrong_a_defaulted_equality_in_a_lambda() {
    let f = format!(
        "namespace legacy {{ inline auto f = [] {{ {LOCAL} \
         return SIZE() + (L{{{{1}}}} == L{{{{2}}}} ? 40 : 0); }}; }}\n"
    );
    known_wrong("lambda", &[EQUAL, &f, CALL].concat(), &[], "finding: legacy::f", 4);
}

#[test]
fn wp636_known_wrong_a_defaulted_equality_in_a_member_of_a_staying_class() {
    let class = format!(
        "namespace legacy {{ struct K {{ char c[SIZE()]; int f() {{ {LOCAL} \
         return (int)sizeof(c) + (L{{{{1}}}} == L{{{{2}}}} ? 40 : 0); }} }}; \
         inline int f() {{ return K{{}}.f(); }} }}\n"
    );
    known_wrong("member", &[EQUAL, &class, CALL].concat(), &[], "finding: legacy::K", 4);
}

/// The other way round: the operator has the macro and stays, and `f` moves.
#[test]
fn wp636_known_wrong_a_defaulted_equality_whose_operator_stays() {
    let equal = EQUAL.replace("return a.v == b.v;", "return SIZE() > 0 && a.v == b.v;");
    let f = function(LOCAL, "L{{1}} == L{{2}} ? 40 : 0").replace("SIZE()", "4");
    let stays = "finding: legacy::operator==(const ext::G &, const ext::G &)";
    known_wrong("operator", &[&*equal, &f, CALL].concat(), &[], stays, 4);
}

/// What ordinary code has instead of the template of the tests above: a
/// library compares all its numbers with one template, and the project has a
/// better operator for one of them.
#[test]
fn wp636_known_wrong_a_defaulted_equality_beside_the_template_of_a_library() {
    let main = "#include \"dep/dep.h\"
namespace ext { template <class D> struct Num { int v; }; struct G : Num<G> {};
template <class D> bool operator==(const Num<D> &, const Num<D> &) { return true; } }
namespace legacy { inline bool operator==(const ext::G &a, const ext::G &b) { return a.v == b.v; } }
";
    let main = [main, &function(LOCAL, "L{{{1}}} == L{{{2}}} ? 40 : 0"), CALL].concat();
    known_wrong("library", &main, &[], F, 4);
}

/// `m.cpp` has no mover. With WP-611 all that it reads is to stay, and
/// `n.cpp`, which shares nothing with it, is still to be published.
#[test]
fn wp636_known_wrong_a_defaulted_equality_in_a_header() {
    let f = function(LOCAL, "L{{1}} == L{{2}} ? 40 : 0").replace("int f()", "inline int f()");
    let header = ["#pragma once\n", EQUAL, &f].concat();
    let alone =
        "namespace legacy { int solo() { return 1; } }\nint n() { return legacy::solo(); }\n";
    let main = "#include \"f.h\"\nint n();\nint main() { return legacy::f() + n(); }\n";
    known_wrong("header", main, &[("f.h", &header), ("n.cpp", alone)], F, 5);
}

/// The same class at namespace scope is right: it has a digest of its own.
#[test]
fn wp636_a_defaulted_equality_at_namespace_scope_keeps_its_operator() {
    let class = "namespace legacy { struct N { ext::G g; bool operator==(const N &) const = default; }; }\n";
    let main = [EQUAL, class, &function("", "N{{1}} == N{{2}} ? 40 : 0"), CALL].concat();
    for standard in ["c++20", "c++23"] {
        let tag = format!("wp636-comparison-namespace-{standard}");
        let extra = [("dep/dep.h", SIZES)];
        let (run, _) =
            migrate_values(standard, &tag, &main, &extra, "", &["--judged-control"], None);
        assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
        assert_eq!(causes(&run.root, &run.summary), [F]);
        same_value(standard, &run.root, &run.summary, 4);
    }
}

/// A library compares its numbers with one template, and the project has a
/// better operator for one of them.
const NUMBERS: &str = "#include <compare>
#include \"dep/dep.h\"
namespace ext { template <class D> struct Num {};
struct G : Num<G> { int v; constexpr G(int x) : v(x) {} };
template <class D> bool operator==(const Num<D> &, const Num<D> &) { return true; }
template <class D> std::strong_ordering operator<=>(const Num<D> &, const Num<D> &) {
  return std::strong_ordering::less; } }
namespace legacy {
inline bool operator==(const ext::G &a, const ext::G &b) { return a.v == b.v; }
inline std::strong_ordering operator<=>(const ext::G &a, const ext::G &b) { return a.v <=> b.v; } }
";

/// A stay parts a class template from the operator of its member: the template
/// stays and the operator moves, or the other way round. The comparison of the
/// instantiation would then take the library's template, and the program would
/// return 44. The front end finds the operator that the sources have, so its
/// row differs and the image is refused. The ordinary run keeps the two
/// together and moves something else.
#[test]
fn wp636_a_class_template_is_not_parted_from_the_operator_of_its_comparison() {
    const EQUAL: &str = "bool operator==(const N &) const = default;";
    const SIZE: &str = "static int s() { return SIZE(); }";
    const WITHHELD: &str = "reader_not_accepted";
    let of = |member: &str, size: &str, compare: &str| {
        format!("template <class T> struct N {{ {member} g; {size} {compare} }};")
    };
    let order = "auto operator<=>(const N &) const = default;";
    let by_operator =
        NUMBERS.replace("{ return a.v == b.v; }", "{ return SIZE() > 0 && a.v == b.v; }");
    let equal = "M{{1}} == M{{2}}";
    for (name, head, class, size, compare, ladders) in [
        ("member", NUMBERS, of("ext::G", SIZE, EQUAL), "M::s()", equal, WITHHELD),
        ("dependent", NUMBERS, of("T", SIZE, EQUAL), "M::s()", equal, WITHHELD),
        ("order", NUMBERS, of("ext::G", SIZE, order), "M::s()", "M{{2}} < M{{1}}", WITHHELD),
        (
            "member-template",
            NUMBERS,
            format!(
                "struct O {{ {} }}; template <class T> using N = O::N<T>;",
                of("ext::G", SIZE, EQUAL)
            ),
            "M::s()",
            equal,
            WITHHELD,
        ),
        (
            "size",
            NUMBERS,
            of("ext::G", "char c[SIZE()];", EQUAL),
            "(int)sizeof(M::c)",
            "M{{1}, {}} == M{{2}, {}}",
            "base_verified",
        ),
        (
            "operator",
            &*by_operator,
            of("ext::G", "static int s() { return 4; }", EQUAL),
            "M::s()",
            equal,
            WITHHELD,
        ),
    ] {
        let main = format!(
            "{head}namespace legacy {{ {class}\nusing M = N<ext::G>;\n\
             int f() {{ return {size} + ({compare} ? 40 : 0); }} }}\n{CALL}"
        );
        for standard in ["c++20", "c++23"] {
            for (mode, options, stop) in [
                ("engine", &["--judged-control"][..], "base_verified"),
                ("ladders", &["--site-ladders"], ladders),
                ("ordinary", &[], "refusal_free"),
            ] {
                let tag = format!("wp636-comparison-template-{name}-{mode}-{standard}");
                let extra = [("dep/dep.h", SIZES)];
                let run = migrate_at(standard, &tag, &main, &extra, "", options, None);
                same_value(standard, &run.root, &run.summary, 4);
                assert_eq!(run.stop(), stop, "{tag}: {:?}", run.summary);
            }
        }
    }
}
