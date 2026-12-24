//! Probes. Each asserts what is wanted.
use super::wp571_split::migrate_at;
use super::wp636_stays::{causes, same_value};

const JUDGED: &[&str] = &["--judged-control"];
const SIZES: &str = "#pragma once
namespace legacy { struct B { char c[4]; }; }
namespace acme { struct B { char c[5]; }; }
#define SIZE() ((int)sizeof(B))
";
/// A library compares its numbers with one template, and the project has a
/// better operator for one of them.
const LIBRARY: &str = "#include \"dep/dep.h\"
namespace ext { template <class D> struct Num {}; struct G : Num<G> { int v; constexpr G(int x) : v(x) {} };
template <class D> bool operator==(const Num<D> &, const Num<D> &) { return true; } }
namespace legacy { inline bool operator==(const ext::G &a, const ext::G &b) { return a.v == b.v; } }
";

/// WRONG ANSWER: 4 before, 44 after, `verified`, also with WP-611 merged in.
/// A class template with a defaulted comparison is parted from the operator of
/// its member: `N` stays for the macro and the operator moves, or the operator
/// stays and `N` moves. The front end selects the library's template in both
/// images, so no row differs.
#[test]
fn zz_a_defaulted_comparison_of_a_class_template_that_stays() {
    let stays = "template <class T> struct N { ext::G g; static int s() { return SIZE(); } \
                 bool operator==(const N &) const = default; };";
    let dependent = "template <class T> struct N { T g; static int s() { return SIZE(); } \
                     bool operator==(const N &) const = default; };";
    let plain = "template <class T> struct N { T g; static int s() { return 4; } \
                 bool operator==(const N &) const = default; };";
    let by_operator = LIBRARY.replace("return a.v ==", "return SIZE() > 0 && a.v ==");
    for (name, head, class) in [
        ("member", LIBRARY, stays),
        ("dependent", LIBRARY, dependent),
        ("operator", &*by_operator, plain),
    ] {
        for standard in ["c++20", "c++23"] {
            let main = format!(
                "{head}namespace legacy {{ {class}\nusing M = N<ext::G>;\n\
                 int f() {{ return M::s() + (M{{{{1}}}} == M{{{{2}}}} ? 40 : 0); }} }}\n\
                 int main() {{ return legacy::f(); }}\n"
            );
            let tag = format!("zz-template-comparison-{name}-{standard}");
            let run = migrate_at(standard, &tag, &main, &[("dep/dep.h", SIZES)], "", JUDGED, None);
            same_value(standard, &run.root, &run.summary, 4);
        }
    }
}

/// Each stay makes the next function lose a name that only a read-only macro
/// writes, so each costs a search. `n.cpp` shares nothing with that file.
#[test]
fn zz_a_chain_of_stays_does_not_end_the_run_for_another_file() {
    let count = 45;
    let mut dep = "#pragma once\nnamespace legacy { inline int only() { return 1; } }\n\
                   #define K() only()\n"
        .to_owned();
    let mut main =
        "#include \"dep/dep.h\"\nnamespace legacy {\nint f0() { return K(); }\n".to_owned();
    for i in 1..count {
        dep += &format!("#define C{0}() f{0}()\n", i - 1);
        main += &format!("int f{i}() {{ return C{}(); }}\n", i - 1);
    }
    main += &format!("}}\nint n();\nint main() {{ return legacy::f{}() + n(); }}\n", count - 1);
    let alone =
        "namespace legacy { int solo() { return 1; } }\nint n() { return legacy::solo(); }\n";
    let extra = [("dep/dep.h", &*dep), ("n.cpp", alone)];
    let flags = ["-std=c++20"];
    let run =
        super::wp571_split::migrate_limited("40", &flags, "zz-chain", &main, &extra, "", JUDGED);
    assert_eq!(run.stop(), "refusal_free");
    same_value("c++20", &run.root, &run.summary, 2);
}

fn judged(tag: &str, main: &str, extra: &[(&str, &str)], value: i32) -> super::wp571_split::Run {
    let run = migrate_at("c++20", &format!("zz-{tag}"), main, extra, "", JUDGED, None);
    same_value("c++20", &run.root, &run.summary, value);
    run
}

/// The error is in a template of a read-only header. Only its frame is in
/// `f`, so `other` moves.
#[test]
fn zz_an_error_in_a_dependency_keeps_what_instantiates_it() {
    let dep = "#pragma once
namespace legacy { struct B {}; inline int look(B) { return 4; } }
namespace acme { struct B {}; }
template <class T> int chk(T t) { return look(t); }
#define MK() B()
";
    let main = "#include \"dep/dep.h\"
namespace legacy { int f() { return chk(MK()); } int other() { return 3; } }
int main() { return legacy::f() + legacy::other(); }
";
    let run = judged("frame", main, &[("dep/dep.h", dep)], 7);
    assert_eq!(causes(&run.root, &run.summary), ["diagnostic: legacy::f()"]);
    assert_eq!(run.side("movers").len(), 1);
}

/// The finding has no unit that moves, and its place is in `C`.
#[test]
fn zz_a_finding_inside_a_class_keeps_that_class_alone() {
    let main = "#include \"dep/dep.h\"
namespace legacy { struct C { union { char c[SIZE()]; }; };
int f() { return (int)sizeof(C); } inline int other() { return 3; } }
int main() { return legacy::f() + legacy::other(); }
";
    let run = judged("place", main, &[("dep/dep.h", SIZES)], 7);
    assert_eq!(causes(&run.root, &run.summary), ["finding: legacy::C"]);
    assert_eq!(run.side("movers").len(), 2);
}

const USED: &str = "#pragma once
namespace legacy { inline int only() { return 1; } }
#define K() only()
#define C0() f0()
#define MINE() legacy::mine()
";

/// `b.cpp` has its first error after the first stay, which is for `m.cpp`.
/// The errors in `g` and `h` follow from the one in `W`.
#[test]
fn zz_the_first_error_goes_alone_for_each_reader() {
    let main = "#include \"dep/dep.h\"
#include \"f0.h\"
namespace legacy { int f0() { return K(); } }
int b();
int main() { return legacy::f0() + b(); }
";
    let b = "#include \"dep/dep.h\"
#include \"f0.h\"
namespace legacy { struct W { using type = decltype(C0()); };
int g() { return W::type{} + 1; }
int h() { W::type t = 2; return t; } }
int b() { return legacy::g() + legacy::h(); }
";
    let f0 = "#pragma once\nnamespace legacy { int f0(); }\n";
    let run = judged("by-reader", main, &[("dep/dep.h", USED), ("f0.h", f0), ("b.cpp", b)], 4);
    let stays = ["diagnostic: legacy::f0()", "diagnostic: legacy::W"];
    assert_eq!(causes(&run.root, &run.summary), stays);
    assert_eq!(run.side("movers").len(), 2);
}

/// `m.cpp` has no mover of its own and `b.cpp` has one. That one is tried
/// first, `m.cpp` is not listed for it, and `q` moves.
#[test]
fn zz_all_that_is_read_stays_only_if_no_rejected_file_has_a_mover() {
    let main = "#include \"h.h\"
namespace L = legacy;
int b();
int main() { return L::h() + b(); }
";
    let b = "#include \"dep/dep.h\"
#include \"q.h\"
namespace legacy { int mine() { return 2; } }
int b() { return MINE() + legacy::q(); }
";
    let h = "#pragma once\nnamespace legacy { inline int h() { return 1; } }\n";
    let q = "#pragma once\nnamespace legacy { inline int q() { return 5; } }\n";
    let extra = [("dep/dep.h", USED), ("h.h", h), ("q.h", q), ("b.cpp", b)];
    let run = judged("own-first", main, &extra, 8);
    let stays = [
        "diagnostic: no member named 'mine' in namespace 'legacy': all of b.cpp: legacy::mine()",
        "diagnostic: expected namespace name: all that m.cpp reads: legacy::h()",
    ];
    assert_eq!(causes(&run.root, &run.summary), stays);
}
