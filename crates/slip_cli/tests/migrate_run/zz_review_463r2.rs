//! Probes. Each asserts what is wanted.
use super::wp571_split::migrate_at;
use super::wp636_stays::same_value;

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
