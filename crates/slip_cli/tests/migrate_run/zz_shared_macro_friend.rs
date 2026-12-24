//! Probes on the other names of a qualified friend's declarator.
use super::dependency_friend_programs::End::{Moves, Nothing, Stays};
use super::dependency_friend_programs::check;
use super::dependency_friends::STANDARDS;

const TEMPLATE: &str =
    "namespace legacy { template <class V> int h(V) { return typename V::T().s; } }\n";
const VALUE: &str = "namespace legacy { template <class V> concept Reads = requires { typename V::T().s; };
template <class V> int h(V) { if constexpr (Reads<V>) return typename V::T().s; else return 9; } }\n";
const CLASS: &str = "namespace legacy { class Text; class Arg { public: typedef Text T; };
class Text { friend int h<>(ARG); int s; public: Text() : s(7) {} }; }\n";

/// An owned macro writes the parameter, and its other use names another `Arg`. No one
/// text of the macro is right for both, so the class stays, as it does on `main`.
/// The value form builds with GCC and returns 9 instead of 7.
#[test]
fn a_shared_macro_that_writes_the_parameter_keeps_the_class() {
    let ends = [Nothing("rejected"), Stays, Stays];
    let main = format!(
        "#define ARG Arg\nstruct Arg {{ int v; }};\ninline int f(ARG a) {{ return a.v; }}\n{CLASS}\
         int main() {{ return f({{7}}) == 7 ? legacy::h(legacy::Arg()) : 1; }}\n"
    );
    for standard in STANDARDS {
        check(standard, "zz-shared", TEMPLATE, &main, &[], ends);
        if standard != "c++17" {
            check(standard, "zz-shared-value", VALUE, &main, &[], ends);
        }
    }
}

/// The same with the other use in another translation unit.
#[test]
fn a_macro_shared_by_two_units_keeps_the_class() {
    let arg = "#pragma once\n#define ARG Arg\n";
    let op = format!("#pragma once\n#include \"dep/dep.h\"\n#include \"arg.h\"\n{CLASS}");
    let second = "#include \"arg.h\"\nstruct Arg { int v; };\n\
                  int second() { ARG a{7}; return a.v; }\n";
    let main = "#include \"op.h\"\nint second();\n\
                int main() { return second() == 7 ? legacy::h(legacy::Arg()) : 9; }\n";
    for standard in STANDARDS {
        let files = [("arg.h", arg), ("op.h", &*op), ("second.cpp", second)];
        check(standard, "zz-units", TEMPLATE, main, &files, [Nothing("rejected"), Stays, Stays]);
    }
}

/// `R` is a member of an inline namespace, and a using-directive at file scope brings
/// it into the global namespace, where GCC finds it from `legacy` too. `main` moves
/// the class with an image that GCC accepts.
#[test]
fn a_parameter_from_a_directive_at_file_scope_does_not_keep_the_class() {
    let dep = "namespace third { inline namespace v1 { struct R { int s = 7; }; } }
using namespace third;
namespace legacy { template <class V, class W> int o(V, W *) { return W().s; } }\n";
    let main = "namespace legacy { class Text { friend int legacy::o<>(R, Text *);\
                int s; public: Text() : s(7) {} }; }\n\
                int main() { return legacy::o(third::R(), (legacy::Text *)0); }\n";
    for standard in STANDARDS {
        check(standard, "zz-directive", dep, main, &[], [Moves("friend int legacy::o<>("); 3]);
    }
}
