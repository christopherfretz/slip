//! KNOWN WRONG, a stated limit (`spec/verify.md` §4): the compilers differ, and
//! no real code is known that has it. In all three modes `slip migrate`
//! publishes both images, and `slip verify` calls them verified.
//!
//! The body of `f<legacy::E>` checks whether `hit(T())` can be called, and
//! `acme` declares `hit` behind the function that uses `f`. Clang and the front
//! end instantiate the body where it is used, and find nothing. GCC does it at
//! the end of the unit, and finds `hit` after the move. The check goes through
//! another attempt (an alias, a class): where the partial specialisation itself
//! looks `hit` up, the image is refused (`verify::associated_namespace_view`).
use super::lost_candidate::{Program, published_values};

const CHECK: &str = "struct Any { template <class T> constexpr Any(const T &) { } };
VIA
template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(ASKED)>::type> { static constexpr int v = 9; };
template <class T> constexpr int f(T) { return X<T>::v; }
";
/// The second inclusion of the header declares `hit`.
const MAIN: &str = "#include \"dep/dep.h\"
namespace legacy { struct E { int v; }; }
int run() { return f(legacy::E{}); }
#define SECOND
#include \"dep/dep.h\"
int main() { return run(); }
";

/// KNOWN WRONG, a stated limit: GCC 13 and 14 give 9 for each published image
/// instead of 7.
#[test]
fn known_wrong_a_later_declaration_is_found_by_the_other_compiler() {
    let class = "template <class U, class Z = void> struct Y { };
template <class U> struct Y<U, decltype(void(hit(U())))> { using type = int; };";
    let alias = "template <class U> using al = decltype(hit(U()));";
    let forms = [("class", class, "typename Y<T>::type()"), ("alias", alias, "al<T>()")];
    let programs = forms.map(|(name, via, asked)| {
        let check = CHECK.replace("VIA", via).replace("ASKED", asked);
        let hit = "namespace acme { int hit(Any); }";
        let dep = format!("#ifndef SECOND\n{check}#else\n{hit}\n#endif\n");
        (Program { name, dep, main: MAIN.to_owned(), older: true }, [7, 7], [7, 9])
    });
    published_values("later-instantiation", &programs);
}
