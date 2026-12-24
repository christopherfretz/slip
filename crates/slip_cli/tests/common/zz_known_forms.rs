//! Images that `slip verify` accepts and that change their value with GCC 13
//! and GCC 14 only, in forms that the table of `spec/verify.md` section 4
//! ("Known wrong: where the compilers differ") does not have.

#![allow(dead_code, reason = "each runner uses a part")]

use super::failed_lookup_programs::{Program, VERIFIED};

const FRIEND: &str = "struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
";
const HIT: &str = "namespace acme { int hit(const K<int> &); }\n";
const PARTIAL: &str = "template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(OPERANDS)>::type> \
{ static constexpr int v = 9; };\n";
const OTHER: &str = "template <class T> constexpr char (&h(...))[7];
template <class T> struct X { static constexpr int v = sizeof(h<T>(0)); };\n";
const VALUE: &str = "#include \"HEADER\"
namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
";

fn program(name: &str, dep: String, main: String, gcc: [i32; 2]) -> Program {
    Program { name: name.to_owned(), dep, main, clang: [7, 7], gcc, said: VERIFIED }
}

/// The function is in the destination, behind an operand that failed. The
/// failure is in an attempt of its own, or the attempt is a deduction.
pub fn behind_a_failed_operand_in_the_destination() -> Vec<Program> {
    let miss = "template <class U> using al = decltype(miss(U()));\n";
    let wrap = format!("{miss}template <class U> auto wrap(U u) -> decltype(hit(u));\n");
    let class =
        "template <class U, class Z = decltype(miss(U()))> struct D { using type = int; };\n";
    let result = "template <class T> auto g(T) -> decltype(miss(T()) + hit(T()));
template <class T> constexpr char (&h(int, decltype(g(T())) * = 0))[9];\n";
    let bound = "template <class T> constexpr auto h(int) -> \
                 char (&)[sizeof(miss(T()) + hit(T())) + 9];\n";
    let default = "template <class T, class U = decltype(miss(T()) + hit(T()))> \
                   constexpr char (&h(int))[9];\n";
    let noexcept = "template <class T> constexpr char \
                    (&h(int, char (*)[noexcept(miss(T()) + hit(T())) + 1] = 0))[9];\n";
    [
        ("alias", miss, "al<T>() + hit(T())"),
        ("alias_and_call", &*wrap, "al<T>() + wrap(T())"),
        ("class_default", class, "(typename D<T>::type(), hit(T()))"),
        ("return_type", result, ""),
        ("array_bound", bound, ""),
        ("template_default", default, ""),
        ("noexcept", noexcept, ""),
    ]
    .map(|(name, form, operands)| {
        let check = match operands {
            "" => OTHER.to_owned(),
            _ => PARTIAL.replace("OPERANDS", operands),
        };
        let dep = format!("{FRIEND}{HIT}{form}{check}");
        program(name, dep, VALUE.to_owned(), [7, 50])
    })
    .into()
}

/// The function is declared behind the use, and the lookup is in an attempt
/// that another one asks for.
pub fn declared_behind_an_attempt_of_its_own() -> Vec<Program> {
    let class = "template <class U, class Z = void> struct Y { };
template <class U> struct Y<U, decltype(void(hit(U())))> { using type = int; };";
    let alias = "template <class U> using al = decltype(hit(U()));";
    [("later_class", class, "typename Y<T>::type()"), ("later_alias", alias, "al<T>()")]
        .map(|(name, via, asked)| {
            let dep = format!(
                "#ifndef SECOND
struct Any {{ template <class T> constexpr Any(const T &) {{ }} }};
{via}
{}template <class T> constexpr int f(T) {{ return X<T>::v; }}
#else\nnamespace acme {{ int hit(Any); }}\n#endif\n",
                PARTIAL.replace("OPERANDS", asked)
            );
            let main = "#include \"HEADER\"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include \"HEADER\"
int main() { return run(); }
";
            program(name, dep, main.to_owned(), [7, 9])
        })
        .into()
}

/// A braced list reaches the parameter's class of a candidate in the
/// destination only by an explicit constructor.
pub fn explicit_constructor() -> Vec<Program> {
    let constraint = "template <class T> constexpr int g(T x) {
  if constexpr (requires { k({}, x); }) return 7; else return 50;
}";
    let deduction = "template <class T> constexpr auto h(T x, int) -> decltype(k({}, x)) \
                     { return 7; }
template <class T> constexpr int h(T, long) { return 50; }
template <class T> constexpr int g(T x) { return h(x, 0); }";
    [("explicit_constraint", constraint), ("explicit_deduction", deduction)]
        .map(|(name, body)| {
            let dep = "struct X { explicit constexpr X() { } };
struct Y { constexpr Y() { } };
namespace acme { constexpr int k(X, int) { return 9; } }
";
            let main = format!(
                "#include \"HEADER\"
namespace legacy {{
constexpr int k(Y, int) {{ return 7; }}
{body}
}}
int main() {{ return legacy::g(0); }}
"
            );
            program(name, dep.to_owned(), main, [7, 50])
        })
        .into()
}
