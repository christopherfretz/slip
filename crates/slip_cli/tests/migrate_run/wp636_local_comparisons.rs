//! A defaulted comparison of a local class calls the comparison of each member.
//! A stay can part the two: a function stays because of a macro, the
//! `operator==` that its local class uses moves, and the comparison would take
//! another one, 44 for 4. The front end records which function it is (WP-611),
//! so that image is rejected, and the operator stays too.
use super::wp571_split::{migrate_at, migrate_limited, migrate_values};
use super::wp584_operators::judged_image;
use super::wp636_stays::{causes, gccs, same_value};
use super::*;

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

/// The first of `stays` has the macro. The image in which it stays alone returns
/// 40 more. It is rejected, and what is moved in the end returns `value`: all
/// but `n.cpp` stays.
fn not_parted(tag: &str, main: &str, extra: &[(&str, &str)], stays: &[&str], value: i32) {
    not_parted_but("n.cpp", tag, main, extra, stays, value);
}

/// The same where a unit of the file `moved` moves, if the program has that file.
fn not_parted_but(
    moved: &str,
    tag: &str,
    main: &str,
    extra: &[(&str, &str)],
    stays: &[&str],
    value: i32,
) {
    let extra: Vec<_> = extra.iter().copied().chain([("dep/dep.h", SIZES)]).collect();
    let alone = extra.iter().any(|(file, _)| *file == "n.cpp");
    let options = &["--judged-control"];
    for standard in ["c++20", "c++23"] {
        let tag = format!("wp636-comparison-{tag}-{standard}");
        let (run, _) = migrate_values(standard, &tag, main, &extra, "", options, None);
        let rest = alone || moved == "m.cpp";
        let stop = if rest { "refusal_free" } else { "base_verified" };
        assert_eq!(run.stop(), stop, "{tag}: {:?}", run.summary);
        assert_eq!(causes(&run.root, &run.summary), stays, "{tag}");
        let changed: Vec<_> = run.patch.lines().filter_map(|l| l.strip_prefix("+++ ")).collect();
        let files: Vec<_> = rest.then_some(moved).into_iter().collect();
        assert_eq!(changed, files, "{tag}");
        same_value(standard, &run.root, &run.summary, value);

        let policy = format!("stay {}\n", stays[0].strip_prefix("finding: ").unwrap());
        let flags = [&*format!("-std={standard}")];
        let tag = format!("{tag}-parted");
        let run = migrate_limited("1", &flags, &tag, main, &extra, &policy, options);
        assert_eq!(run.stop(), "budget_exhausted", "{tag}: {:?}", run.summary);
        let image = judged_image(&run.root, &run.summary);
        for (file, text) in extra.iter().chain(&[("m.cpp", main)]) {
            if !file.contains('/') && !image.join(file).exists() {
                fs::write(image.join(file), text).unwrap();
            }
        }
        for mut compiler in [oracle::oracle().link()].into_iter().chain(gccs()) {
            compiler.args([flags[0], "-w", "-I"]).arg(run.root.join("src"));
            compiler.arg(image.join("m.cpp"));
            if alone {
                compiler.arg(image.join("n.cpp"));
            }
            let program = run.root.join("parted");
            let out = compiler.arg("-o").arg(&program).output().unwrap();
            assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
            let code = proc::program(&program).status().unwrap().code();
            assert_eq!(code, Some(value + 40), "{tag}: {compiler:?}");
        }
    }
}

fn function(local: &str, compare: &str) -> String {
    format!("namespace legacy {{ int f() {{ {local} return SIZE() + ({compare}); }} }}\n")
}

const F: &str = "finding: legacy::f()";
/// The comparison of the compiled code names it (WP-799).
const OPERATOR: &str = "emitted: legacy::operator==(const ext::G &, const ext::G &)";

#[test]
fn wp636_a_defaulted_equality_keeps_its_operator() {
    let _back_out = back_out::back_out();
    let main = [EQUAL, &function(LOCAL, "L{{1}} == L{{2}} ? 40 : 0"), CALL].concat();
    not_parted("equal", &main, &[], &[F, OPERATOR], 4);
}

#[test]
fn wp636_a_defaulted_equality_used_for_an_inequality_keeps_its_operator() {
    let _back_out = back_out::back_out();
    let main = [EQUAL, &function(LOCAL, "L{{1}} != L{{2}} ? 0 : 40"), CALL].concat();
    not_parted("unequal", &main, &[], &[F, OPERATOR], 4);
}

#[test]
fn wp636_a_defaulted_three_way_comparison_keeps_its_operator() {
    let _back_out = back_out::back_out();
    let main = "#include <compare>
#include \"dep/dep.h\"
namespace ext { struct G { int v; }; }
using Order = std::strong_ordering;
template <class T> Order operator<=>(const T &, const T &) { return Order::equal; }
namespace legacy { inline Order operator<=>(const ext::G &a, const ext::G &b) { return a.v <=> b.v; } }
";
    let local = "struct L { ext::G g; Order operator<=>(const L &) const = default; };";
    let main = [main, &function(local, "L{{1}} < L{{2}} ? 0 : 40"), CALL].concat();
    let operator = "emitted: legacy::operator<=>(const ext::G &, const ext::G &)";
    not_parted("order", &main, &[], &[F, operator], 4);
}

/// The defaulted `<=>` has a written result type, so it calls `==` and `<`.
#[test]
fn wp636_a_three_way_comparison_made_of_two_operators_keeps_them() {
    let _back_out = back_out::back_out();
    let less = "#include <compare>
template <class T> bool operator<(const T &, const T &) { return false; }
namespace legacy { inline bool operator<(const ext::G &a, const ext::G &b) { return a.v < b.v; } }
";
    let local =
        "struct L { ext::G g; std::weak_ordering operator<=>(const L &) const = default; };";
    let main = [EQUAL, less, &function(local, "L{{1}} < L{{2}} ? 0 : 40"), CALL].concat();
    let operators = "emitted: legacy::operator<(const ext::G &, const ext::G &); \
         emitted: legacy::operator==(const ext::G &, const ext::G &)";
    not_parted("two-operators", &main, &[], &[F, operators], 4);
}

#[test]
fn wp636_a_defaulted_equality_of_a_base_and_of_an_array_keeps_its_operator() {
    let _back_out = back_out::back_out();
    let base = "struct A { ext::G g; bool operator==(const A &) const = default; };
struct L : A { bool operator==(const L &) const = default; };";
    let array = "struct L { ext::G g[1]; bool operator==(const L &) const = default; };";
    for (name, local) in [("base", base), ("array", array)] {
        let main = [EQUAL, &function(local, "L{{1}} == L{{2}} ? 40 : 0"), CALL].concat();
        not_parted(name, &main, &[], &[F, OPERATOR], 4);
    }
}

#[test]
fn wp636_a_defaulted_equality_in_a_lambda_keeps_its_operator() {
    let _back_out = back_out::back_out();
    let f = format!(
        "namespace legacy {{ inline auto f = [] {{ {LOCAL} \
         return SIZE() + (L{{{{1}}}} == L{{{{2}}}} ? 40 : 0); }}; }}\n"
    );
    not_parted("lambda", &[EQUAL, &f, CALL].concat(), &[], &["finding: legacy::f", OPERATOR], 4);
}

#[test]
fn wp636_a_defaulted_equality_in_a_member_of_a_staying_class_keeps_its_operator() {
    let _back_out = back_out::back_out();
    let class = format!(
        "namespace legacy {{ struct K {{ char c[SIZE()]; int f() {{ {LOCAL} \
         return (int)sizeof(c) + (L{{{{1}}}} == L{{{{2}}}} ? 40 : 0); }} }}; \
         inline int f() {{ return K{{}}.f(); }} }}\n"
    );
    let main = [EQUAL, &class, CALL].concat();
    // `f` calls the class that stays, and moves.
    not_parted_but("m.cpp", "member", &main, &[], &["finding: legacy::K", OPERATOR], 4);
}

/// The other way round: the operator has the macro and stays, and `f` would move.
#[test]
fn wp636_a_defaulted_equality_stays_with_its_operator() {
    let _back_out = back_out::back_out();
    let equal = EQUAL.replace("return a.v == b.v;", "return SIZE() > 0 && a.v == b.v;");
    let f = function(LOCAL, "L{{1}} == L{{2}} ? 40 : 0").replace("SIZE()", "4");
    let stays = "finding: legacy::operator==(const ext::G &, const ext::G &)";
    not_parted("operator", &[&*equal, &f, CALL].concat(), &[], &[stays, "emitted: legacy::f()"], 4);
}

/// What ordinary code has instead of the template of the tests above: a
/// library compares all its numbers with one template, and the project has a
/// better operator for one of them.
#[test]
fn wp636_a_defaulted_equality_beside_the_template_of_a_library_keeps_its_operator() {
    let _back_out = back_out::back_out();
    let main = "#include \"dep/dep.h\"
namespace ext { template <class D> struct Num { int v; }; struct G : Num<G> {};
template <class D> bool operator==(const Num<D> &, const Num<D> &) { return true; } }
namespace legacy { inline bool operator==(const ext::G &a, const ext::G &b) { return a.v == b.v; } }
";
    let main = [main, &function(LOCAL, "L{{{1}}} == L{{{2}}} ? 40 : 0"), CALL].concat();
    not_parted("library", &main, &[], &[F, OPERATOR], 4);
}

/// `m.cpp` has no mover. All that it reads stays, and `n.cpp`, which shares
/// nothing with it, is published.
#[test]
fn wp636_a_defaulted_equality_in_a_header_keeps_its_operator() {
    let _back_out = back_out::back_out();
    let f = function(LOCAL, "L{{1}} == L{{2}} ? 40 : 0").replace("int f()", "inline int f()");
    let header = ["#pragma once\n", EQUAL, &f].concat();
    let alone =
        "namespace legacy { int solo() { return 1; } }\nint n() { return legacy::solo(); }\n";
    let main = "#include \"f.h\"\nint n();\nint main() { return legacy::f() + n(); }\n";
    not_parted("header", main, &[("f.h", &header), ("n.cpp", alone)], &[F, OPERATOR], 5);
}

/// The same class at namespace scope is right: it has a digest of its own.
#[test]
fn wp636_a_defaulted_equality_at_namespace_scope_keeps_its_operator() {
    let _back_out = back_out::back_out();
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
/// row differs and the image is refused. The engine then lets the other one stay
/// too, which the compiled code names (WP-799), and publishes the rest. The
/// ordinary run keeps the two together and moves something else.
#[test]
fn wp636_a_class_template_is_not_parted_from_the_operator_of_its_comparison() {
    const EQUAL: &str = "bool operator==(const N &) const = default;";
    const SIZE: &str = "static int s() { return SIZE(); }";
    let _back_out = back_out::back_out();
    let of = |member: &str, size: &str, compare: &str| {
        format!("template <class T> struct N {{ {member} g; {size} {compare} }};")
    };
    let order = "auto operator<=>(const N &) const = default;";
    let by_operator =
        NUMBERS.replace("{ return a.v == b.v; }", "{ return SIZE() > 0 && a.v == b.v; }");
    let equal = "M{{1}} == M{{2}}";
    for (name, head, class, size, compare) in [
        ("member", NUMBERS, of("ext::G", SIZE, EQUAL), "M::s()", equal),
        ("dependent", NUMBERS, of("T", SIZE, EQUAL), "M::s()", equal),
        ("order", NUMBERS, of("ext::G", SIZE, order), "M::s()", "M{{2}} < M{{1}}"),
        (
            "member-template",
            NUMBERS,
            format!(
                "struct O {{ {} }}; template <class T> using N = O::N<T>;",
                of("ext::G", SIZE, EQUAL)
            ),
            "M::s()",
            equal,
        ),
        (
            "size",
            NUMBERS,
            of("ext::G", "char c[SIZE()];", EQUAL),
            "(int)sizeof(M::c)",
            "M{{1}, {}} == M{{2}, {}}",
        ),
        (
            "operator",
            &*by_operator,
            of("ext::G", "static int s() { return 4; }", EQUAL),
            "M::s()",
            equal,
        ),
    ] {
        let main = format!(
            "{head}namespace legacy {{ {class}\nusing M = N<ext::G>;\n\
             int f() {{ return {size} + ({compare} ? 40 : 0); }} }}\n{CALL}"
        );
        for standard in ["c++20", "c++23"] {
            for (mode, options, stop) in [
                ("engine", &["--judged-control"][..], "refusal_free"),
                ("ladders", &["--site-ladders"], "base_verified"),
                ("ordinary", &[], "refusal_free"),
            ] {
                let tag = format!("wp636-comparison-template-{name}-{mode}-{standard}");
                let extra = [("dep/dep.h", SIZES)];
                let run = migrate_at(standard, &tag, &main, &extra, "", options, None);
                same_value(standard, &run.root, &run.summary, 4);
                assert_eq!(run.stop(), stop, "{tag}: {:?}", run.summary);
                if mode == "engine" && name != "operator" {
                    let stays = causes(&run.root, &run.summary);
                    let [_, .., operator] = &stays[..] else { panic!("{tag}: {stays:?}") };
                    let named = if name == "order" { "<=>" } else { "==" };
                    let unit = format!("emitted: legacy::operator{named}(const ext::G &");
                    assert!(operator.starts_with(&unit), "{tag}: {stays:?}");
                }
                if (name, mode) == ("operator", "engine") {
                    let operator = "finding: legacy::operator==(const ext::G &, const ext::G &)";
                    let stays = [operator, "emitted: legacy::N"];
                    assert_eq!(causes(&run.root, &run.summary), stays, "{tag}");
                    assert!(run.patch.contains("+using M = ::legacy::N<ext::G>;"), "{tag}");
                }
            }
        }
    }
}
