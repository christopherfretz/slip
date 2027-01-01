//! WP-1093, `docs/wp/WP-1093.md`: what the front end's WP-6987 and WP-6989 bring to a run that
//! decides by the outcome digest. A reader with a weak reference as libstdc++ writes it, and
//! one with `std::make_index_sequence` of a dependent bound, have a digest.
use super::super::equal_undecided::value;
use super::wp982::{Run, items, published};
use super::wp1061::compilers;
use super::*;

/// The one reader is accepted by an equal digest, and the published `m.cpp` is `image`, byte
/// for byte. The program returns 0 before and after.
fn equal(tag: &str, main: &str, image: &str, test: &str) {
    for (compiler, standard) in compilers(test) {
        let run = Run { tag, dep: "", main, policy: "", more: &[] };
        let ended = run.by(&compiler, standard, &ONLY);
        let at = format!("{tag}, {} at {standard}: {}", compiler.name, ended.out);
        published(&ended, &compiler, standard, [0, 0]);
        assert_eq!(ended.table("accepted", "equal"), 1, "{at}");
        assert_eq!(ended.count("decided_by_digest"), Some(1), "{at}");
        assert!(ended.reasons().is_empty(), "{at}");
        let written = fs::read_to_string(ended.ran.root.join("image/m.cpp")).unwrap();
        assert_eq!(written, image, "{at}");
    }
}

/// The thread layer of libstdc++ (`gthr`) writes a weak reference for each function of the
/// C library that a program may run without: the type is a declared function's, and no
/// declaration has the name in the string. Nothing defines it here, so it is null.
#[test]
fn wp1093_a_weak_reference_to_an_undeclared_symbol_is_published() {
    let main = "extern \"C\" int create(int);
static __typeof(create) held __attribute__((__weakref__(\"undeclared_create\")));
namespace legacy { int run(int n) { return held ? held(n) : n; } }
int main() { return legacy::run(3) - 3; }\n";
    let image = "extern \"C\" int create(int);
static __typeof(create) held __attribute__((__weakref__(\"undeclared_create\")));
namespace acme { int run(int n) { return held ? held(n) : n; } }
int main() { return acme::run(3) - 3; }\n";
    let test = "wp1093_a_weak_reference_to_an_undeclared_symbol_is_published";
    equal("wp1093-undeclared", main, image, test);
}

/// The unit declares the target, and defines it. The string names that function, which
/// does not move.
#[test]
fn wp1093_a_weak_reference_to_a_declared_function_is_published() {
    let main = "extern \"C\" int target(int);
static __typeof(target) held __attribute__((__weakref__(\"target\")));
namespace legacy { int run(int n) { return held ? held(n) : 0; } }
extern \"C\" int target(int n) { return n + 1; }
int main() { return legacy::run(3) - 4; }\n";
    let image = "extern \"C\" int target(int);
static __typeof(target) held __attribute__((__weakref__(\"target\")));
namespace acme { int run(int n) { return held ? held(n) : 0; } }
extern \"C\" int target(int n) { return n + 1; }
int main() { return acme::run(3) - 4; }\n";
    let test = "wp1093_a_weak_reference_to_a_declared_function_is_published";
    equal("wp1093-declared", main, image, test);
}

/// The return type names `std::make_index_sequence` with a bound of the template's own
/// parameters, so the bound is dependent in the signature of each instance.
#[test]
fn wp1093_an_index_sequence_of_a_dependent_bound_is_published() {
    let main = "#include <utility>
namespace legacy {
template <std::size_t... I, class... T>
int total(std::index_sequence<I...>, T... t) { return ((t * static_cast<int>(I)) + ... + 0); }
template <class... T>
auto sum(T... t) -> decltype(total(std::make_index_sequence<sizeof...(T)>(), t...)) {
  return total(std::make_index_sequence<sizeof...(T)>(), t...);
}
}
int main() { return legacy::sum(5, 6, 7) - 20; }\n";
    let image = "#include <utility>
namespace acme {
template <std::size_t... I, class... T>
int total(std::index_sequence<I...>, T... t) { return ((t * static_cast<int>(I)) + ... + 0); }
template <class... T>
auto sum(T... t) -> decltype(total(std::make_index_sequence<sizeof...(T)>(), t...)) {
  return total(std::make_index_sequence<sizeof...(T)>(), t...);
}
}
int main() { return acme::sum(5, 6, 7) - 20; }\n";
    let test = "wp1093_an_index_sequence_of_a_dependent_bound_is_published";
    equal("wp1093-sequence", main, image, test);
}

/// Nothing is published. The one item is an unknown digest, for `reasons`. The image that is
/// not published is right: it builds and returns 0, as the source does.
fn unknown(tag: &str, main: &str, reasons: &[&str], by: &(Compiler, &str)) {
    let (compiler, standard) = by;
    let run = Run { tag, dep: "", main, policy: "", more: &[] };
    let ended = run.by(compiler, standard, &ONLY);
    let at = format!("{tag}, {} at {standard}: {}", compiler.name, ended.out);
    assert_eq!(items(&ended), [["proof", "digest_unknown"]], "{at}");
    assert_eq!(ended.reasons(), reasons, "{at}");
    let image = ended.ran.root.join("by-hand");
    fs::create_dir_all(&image).unwrap();
    fs::write(image.join("m.cpp"), main.replace("legacy", "acme")).unwrap();
    let values =
        [&ended.ran.root.join("src"), &image].map(|tree| value(compiler, standard, tree, "-O0"));
    assert_eq!(values, [0, 0], "{at}");
}

/// A limit that the front end states: the target is an `alias` of the unit, which its table
/// of symbols does not have.
#[test]
fn limit_wp1093_a_weak_reference_to_an_alias_is_unknown() {
    let main = "extern \"C\" int real(int n) { return n + 1; }
extern \"C\" int second(int) __attribute__((alias(\"real\")));
static int held(int) __attribute__((__weakref__(\"second\")));
namespace legacy { int run(int n) { return held ? held(n) : 0; } }
int main() { return legacy::run(3) - 4; }\n";
    for by in compilers("limit_wp1093_a_weak_reference_to_an_alias_is_unknown") {
        unknown("wp1093-alias", main, &["source: SymbolNameString"], &by);
    }
}

/// A limit that the front end states: the other builtins that make a pack have no key in a
/// signature. Clang 19 has `__type_pack_element`, and GCC `__integer_pack`.
#[test]
fn limit_wp1093_another_pack_builtin_in_a_signature_is_unknown() {
    let element = "namespace legacy {
template <class... T> __type_pack_element<0, T...> first(T... t) { return (t + ...); }
}
int main() { return legacy::first(1, 2) - 3; }\n";
    let pack = "namespace legacy {
template <unsigned long... I> struct Seq { int n = (static_cast<int>(I) + ... + 0); };
template <unsigned long N> Seq<__integer_pack(N)...> pick() { return {}; }
}
int main() { return legacy::pick<3>().n - 3; }\n";
    let reasons = [
        "image: Unkeyable(Unsupported)",
        "source: RefersToUnkeyable(Unsupported)",
        "source: Unkeyable(Unsupported)",
    ];
    for by in compilers("limit_wp1093_another_pack_builtin_in_a_signature_is_unknown") {
        let clang = by.1 == "c++17";
        let (tag, main) = if clang { ("wp1093-element", element) } else { ("wp1093-pack", pack) };
        unknown(tag, main, &reasons, &by);
    }
}
