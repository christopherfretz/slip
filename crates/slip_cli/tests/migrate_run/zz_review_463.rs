//! Probes. Each asserts what is wanted.
use super::wp571_split::migrate_at;
use super::wp636_stays::{control, same_value};

const JUDGED: &[&str] = &["--judged-control"];
const SIZES: &str = "#pragma once
namespace legacy { struct B { char c[4]; }; }
namespace acme { struct B { char c[5]; }; }
#define SIZE() ((int)sizeof(B))
";
const ANY: &str = "#include \"dep/dep.h\"
namespace ext { struct G { int v; }; }
template <class T> bool operator==(const T &, const T &) { return true; }
namespace legacy { inline bool operator==(const ext::G &a, const ext::G &b) { return a.v == b.v; } }
";

/// WRONG ANSWER: 4 before, 44 after, `verified`. `f` stays for the macro and
/// the operator moves. The defaulted comparison of `L` then takes the template.
#[test]
fn zz_a_defaulted_comparison_in_a_function_that_stays() {
    let bodies = [
        "int f() { struct L { ext::G g; bool operator==(const L &) const = default; }; \
         return SIZE() + (L{{1}} == L{{2}} ? 40 : 0); }",
        "struct K { char c[SIZE()]; int f() { struct L { ext::G g; bool operator==(const L &) const = default; }; \
         return (int)sizeof(c) + (L{{1}} == L{{2}} ? 40 : 0); } }; inline int f() { return K{}.f(); }",
        "inline auto f = [] { struct L { ext::G g; bool operator==(const L &) const = default; }; \
         return SIZE() + (L{{1}} == L{{2}} ? 40 : 0); };",
    ];
    for (i, body) in bodies.iter().enumerate() {
        for standard in ["c++20", "c++23"] {
            let main = format!(
                "{ANY}namespace legacy {{ {body} }}\nint main() {{ return legacy::f(); }}\n"
            );
            let tag = format!("zz-local-comparison-{i}-{standard}");
            let run = migrate_at(standard, &tag, &main, &[("dep/dep.h", SIZES)], "", JUDGED, None);
            same_value(standard, &run.root, &run.summary, 4);
        }
    }
}

const ALONE: &str =
    "namespace legacy { int solo() { return 1; } }\nint n() { return legacy::solo(); }\n";

/// `n.cpp` shares nothing with the file that is rejected, and is not
/// published. With the `stay` line of each program it is.
#[test]
fn zz_a_rejected_file_without_a_mover_costs_what_it_reads() {
    let own = "#pragma once\nnamespace legacy { inline int h() { return 2; } }\n";
    let programs = [
        (
            "alias",
            "#include \"h.h\"\nnamespace L = legacy;\nint n();\nint main() { return L::h() + n(); }\n",
            "",
            "stay legacy::h\n",
        ),
        (
            "macro",
            "#include \"h.h\"\n#include \"dep/dep.h\"\nint n();\nint main() { return CALL() + n(); }\n",
            "#pragma once\n#define CALL() legacy::h()\n",
            "stay legacy::h\n",
        ),
    ];
    for (name, main, dep, stay) in programs {
        for policy in [stay, ""] {
            let extra = [("h.h", own), ("n.cpp", ALONE), ("dep/dep.h", dep)];
            let tag = format!("zz-alone-{name}-{}", policy.len());
            let run = migrate_at("c++20", &tag, main, &extra, policy, JUDGED, None);
            assert_eq!(
                run.stop(),
                "refusal_free",
                "{name} {policy:?}: {:?}",
                control(&run.summary)
            );
            same_value("c++20", &run.root, &run.summary, 3);
        }
    }
}

/// One plan and one judgment for each error of a file. 45 functions with one
/// macro spend the default budget, and nothing is published.
#[test]
fn zz_many_functions_with_one_lost_name() {
    let dep =
        "#pragma once\nnamespace legacy { inline int only() { return 1; } }\n#define K() only()\n";
    let fns: Vec<_> = (0..45).map(|i| format!("int f{i}() {{ return K(); }}\n")).collect();
    let sum: Vec<_> = (0..45).map(|i| format!("legacy::f{i}()")).collect();
    let main = format!(
        "#include \"dep/dep.h\"\nnamespace legacy {{\n{}int unrelated() {{ return 2; }}\n}}\n\
         int main() {{ return {} + legacy::unrelated(); }}\n",
        fns.concat(),
        sum.join(" + ")
    );
    let run = migrate_at("c++20", "zz-many", &main, &[("dep/dep.h", dep)], "", JUDGED, None);
    assert_eq!(run.stop(), "refusal_free", "{:?}", run.summary);
    same_value("c++20", &run.root, &run.summary, 47);
}
