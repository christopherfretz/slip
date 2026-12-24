//! Wrong images: the failed row's own namespaces hold no function, and GCC
//! goes on to a lookup in another namespace of the same move, which does.
//! Clang's value stays 7. Main refuses each.

use super::associated_namespace_view::Expect::{Same, WrongGcc};
use super::associated_namespace_view::{check_at, moved};

const ALL: [&str; 3] = ["c++17", "c++20", "c++23"];
const PRELUDE: &str = "struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
";
const VALUE: &str = "constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
";

fn partial(expression: &str) -> String {
    format!(
        "template <class T, class U = void> struct X {{ static constexpr int v = 7; }};
template <class T> struct V {{ using type = void; }};
template <class T> struct X<T, typename V<decltype({expression})>::type> \
{{ static constexpr int v = 9; }};
"
    )
}

/// The operand behind the failed one has a class of a nested namespace, or
/// the failed one has, and the function is in the other namespace.
#[test]
fn zz_a_function_of_another_moved_namespace_behind_a_failed_operand() {
    let owned = "namespace legacy { namespace in { struct F { }; }
struct E { int v; using Q = in::F; in::F q; }; }\n";
    let nested = "namespace acme { namespace in { int hit(const K<int> &); } }\n";
    let equal =
        "namespace acme { namespace in { bool operator==(const K<int> &, const K<int> &); } }\n";
    let outer = "namespace acme { int hit(const K<int> &); namespace in { } }\n";
    let empty = "namespace acme { namespace in { } }\n";
    let programs = [
        ("nested_type", nested, "miss(T()) + hit(typename T::Q())", WrongGcc(50)),
        (
            "nested_type_after_comparison",
            nested,
            "(T() == T()) + hit(typename T::Q())",
            WrongGcc(50),
        ),
        ("member", nested, "miss(T()) + hit(T().q)", WrongGcc(50)),
        ("member_comparison", equal, "(T() == T()) || (T().q == T().q)", WrongGcc(50)),
        ("outer", outer, "miss(typename T::Q()) + hit(T())", WrongGcc(50)),
        ("twin", empty, "miss(T()) + hit(typename T::Q())", Same),
    ]
    .map(|(name, acme, asked, expect)| {
        let dep = format!("{PRELUDE}{acme}{}", partial(asked));
        moved(name, dep, format!("{owned}{VALUE}"), expect)
    });
    check_at(&ALL, "zz-other", &programs, "");
}

/// The class is complete only at the end of the unit, and a base of it brings
/// the nested namespace there.
#[test]
fn zz_a_class_completed_behind_the_lookup_brings_another_moved_namespace() {
    let programs = [("base", "int hit(Any);", WrongGcc(9)), ("base_twin", "", Same)].map(
        |(name, function, expect)| {
            let check = partial("hit(T())");
            let dep = format!(
                "#ifndef SECOND\n{PRELUDE}{check}template <class T> constexpr int f(T) \
{{ return X<T>::v; }}\n#else\nnamespace acme {{ namespace in {{ {function} }} }}\n#endif\n"
            );
            let source = format!(
                "namespace legacy {{ namespace in {{ struct B {{ }}; }} struct E; }}
extern legacy::E *e;
int run() {{ return f(e); }}
#define SECOND
#include \"dep/{name}.h\"
namespace legacy {{ struct E : in::B {{ }}; }}
legacy::E *e = nullptr;
int main() {{ return run(); }}
"
            );
            moved(name, dep, source, expect)
        },
    );
    check_at(&ALL, "zz-completed", &programs, "");
}
