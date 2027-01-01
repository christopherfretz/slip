//! WP-1094, `docs/wp/WP-1094.md`: what the front end's WP-6977, WP-6990 and WP-6998 bring to a
//! run that decides by the outcome digest. A class that stays splits the opening around it, and
//! the order of emission is compared by the names that take a number on first use.
use super::super::equal_undecided::value;
use super::wp982::{Run, items, published};
use super::wp1061::compilers;
use super::*;

/// The one reader is accepted by an equal digest, and the published `m.cpp` is `image`, byte
/// for byte. The program returns 0 before and after.
fn equal(run: &Run<'_>, image: &str, by: &(Compiler, &str)) {
    let (compiler, standard) = by;
    let ended = run.by(compiler, standard, &ONLY);
    let at = format!("{}, {} at {standard}: {}", run.tag, compiler.name, ended.out);
    published(&ended, compiler, standard, [0, 0]);
    assert_eq!(ended.table("accepted", "equal"), 1, "{at}");
    assert_eq!(ended.count("decided_by_digest"), Some(1), "{at}");
    assert!(ended.reasons().is_empty(), "{at}");
    for (file, text) in [("m.cpp", image), ("dep/dep.h", run.dep)] {
        let tree = ended.ran.root.join("image");
        assert_eq!(fs::read_to_string(tree.join(file)).unwrap(), text, "{file}, {at}");
    }
}

/// `Sink` stays, so the image closes the opening after `one` and opens another for `FIRST`.
/// The instance of `twice` that `FIRST` needs is made before the block of `FIRST`: before both
/// functions in the source, and between them in the image. Each function has a closure, and
/// the name of the instance takes no number.
#[test]
fn wp1094_two_closures_around_an_instance_in_another_order_are_published() {
    let main = "template <class T> static constexpr int twice(T n) { return n + n; }
namespace legacy {
inline int one(int n) { return [](int k) { return k + 1; }(n); }
class Sink;
enum Mode { FIRST = twice(2) };
inline int two(int n) { return [](int k) { return k * 2; }(n); }
}
int main() { return legacy::two(legacy::one(1)) - legacy::FIRST; }\n";
    let image = "template <class T> static constexpr int twice(T n) { return n + n; }
namespace acme {
inline int one(int n) { return [](int k) { return k + 1; }(n); }
} namespace legacy { class Sink; } namespace acme {
enum Mode { FIRST = twice(2) };
inline int two(int n) { return [](int k) { return k * 2; }(n); }
}
int main() { return acme::two(acme::one(1)) - acme::FIRST; }\n";
    let policy = "stay legacy::Sink\n";
    let run = Run { tag: "wp1094-order", dep: "", main, policy, more: &[] };
    for by in compilers("wp1094_two_closures_around_an_instance_in_another_order_are_published") {
        equal(&run, image, &by);
    }
}

/// The new root is shorter, so each `asm` statement has another place in its file. An empty one
/// has no instruction whose place a compiler could report.
#[test]
fn wp1094_an_empty_asm_statement_is_published() {
    let dep = "#pragma once
namespace legacy { namespace vend { inline int one() { return 1; } } }
#define BARRIER() __asm__ volatile(\"\" : : : \"memory\")\n";
    let main = "#include \"dep/dep.h\"
namespace legacy {
int kept(int n) { __asm__(\"\"); return n + vend::one(); }
int fence(int n) { int k = vend::one(); BARRIER(); return n + k; }
}
int main() { return legacy::kept(1) + legacy::fence(2) - 5; }\n";
    let image = "#include \"dep/dep.h\"
namespace acme {
int kept(int n) { __asm__(\"\"); return n + ::legacy::vend::one(); }
int fence(int n) { int k = ::legacy::vend::one(); BARRIER(); return n + k; }
}
int main() { return acme::kept(1) + acme::fence(2) - 5; }\n";
    let run = Run { tag: "wp1094-asm", dep, main, policy: "", more: &[] };
    for by in compilers("wp1094_an_empty_asm_statement_is_published") {
        equal(&run, image, &by);
    }
}

const ORDER: &str = "image: NotCovered(order of declarations changed)";

/// Nothing is published: the one item is an unknown digest, for the order. `image` is what the
/// run would have written. The result is the value of the source and of `image`.
fn same_value(run: &Run<'_>, image: &str, standard: &str) -> [i32; 2] {
    let ended = run.run(standard, &ONLY);
    let at = format!("{} at {standard}: {}", run.tag, ended.out);
    assert_eq!(items(&ended), [["proof", "digest_unknown"]], "{at}");
    assert_eq!(ended.reasons(), [ORDER], "{at}");
    assert_eq!(ended.table("accepted", "unknown"), 1, "{at}");
    let tree = ended.ran.root.join("by-hand");
    fs::create_dir_all(&tree).unwrap();
    fs::write(tree.join("m.cpp"), image).unwrap();
    [&ended.ran.root.join("src"), &tree].map(|tree| value(&clang(), standard, tree, "-O0"))
}

/// The closure types `First` and `Second` are numbered by their first use, and `named` calls
/// the instance of `call` whose symbol has the number 0. GCC writes no such number.
const NUMBERED: &str = "static auto first = [] { return 1; };
static auto second = [] { return 2; };
using First = decltype(first);
using Second = decltype(second);
template <class T> static constexpr int size() { return 1; }
template <class T> static int call() { return T{}(); }
template <class T> __attribute__((used)) static constexpr T made = T{};
extern \"C\" int named() asm(\"_ZL4callI3$_0Eiv\");\n";

/// A false equal of the front end before its WP-6977. An alias stays, and nothing counted it:
/// `made<Second>` is handed over before the one block of the source, and before the first of
/// two in the image, while the name of `size<First>` is taken before the second. The front
/// end's own compiler numbers the two closures the other way then: the source returns 1 and
/// the image 2. Clang gives `made<Second>` the number 0 in both, so its program has the same
/// value: for Clang the image is right.
#[test]
fn limit_wp1094_a_name_taken_after_a_hand_over_is_unknown() {
    let main = format!(
        "{NUMBERED}namespace legacy {{
static_assert(&made<Second> != nullptr);
using Kept = int;
enum Mode {{ SIZE = size<First>() }};
Kept both() {{ return call<First>() * 10 + call<Second>(); }}
}}
int main() {{ return named() + legacy::both() - 12; }}\n"
    );
    let image = format!(
        "{NUMBERED}namespace acme {{
static_assert(&made<Second> != nullptr);
}} namespace legacy {{ using Kept = int; }} namespace acme {{
enum Mode {{ SIZE = size<First>() }};
::legacy::Kept both() {{ return call<First>() * 10 + call<Second>(); }}
}}
int main() {{ return named() + acme::both() - 12; }}\n"
    );
    let policy = "stay legacy::Kept\n";
    let run = Run { tag: "wp1094-hand-over", dep: "", main: &main, policy, more: &[] };
    for standard in ["c++20", "gnu++23"] {
        assert_eq!(same_value(&run, &image, standard), [2, 2], "{standard}");
    }
}

/// The image of this one is wrong, and its digest was unknown before too. `one` is emitted
/// before the name of `size<Second>` is taken in the image, and after it in the source, so
/// `named` calls another instance.
#[test]
fn wp1094_a_number_that_another_closure_gets_is_refused() {
    let main = format!(
        "{NUMBERED}namespace legacy {{
int one() {{ return call<First>(); }}
class Sink;
enum Mode {{ SIZE = size<Second>() }};
int both() {{ return call<First>() * 10 + call<Second>(); }}
}}
int main() {{ return named() + legacy::both() - 12; }}\n"
    );
    let image = format!(
        "{NUMBERED}namespace acme {{
int one() {{ return call<First>(); }}
}} namespace legacy {{ class Sink; }} namespace acme {{
enum Mode {{ SIZE = size<Second>() }};
int both() {{ return call<First>() * 10 + call<Second>(); }}
}}
int main() {{ return named() + acme::both() - 12; }}\n"
    );
    let policy = "stay legacy::Sink\n";
    let run = Run { tag: "wp1094-number", dep: "", main: &main, policy, more: &[] };
    for standard in ["c++20", "gnu++23"] {
        assert_eq!(same_value(&run, &image, standard), [2, 1], "{standard}");
    }
}

/// Two using-directives bring two templates `Box`. Clang and GCC refuse the base, and the
/// front end does now. It took one of the two before, and the image was published.
#[test]
fn wp1094_a_base_that_two_directives_bring_does_not_parse() {
    let main = "namespace east { template <class T> struct Box { T v; }; }
namespace west { template <class T> struct Box { T w; }; }
using namespace east;
using namespace west;
namespace legacy { int held() { struct Own : Box<int> {}; return sizeof(Own) != 0; } }
int main() { return legacy::held() - 1; }\n";
    let run = Run { tag: "wp1094-two-boxes", dep: "", main, policy: "", more: &[] };
    for (compiler, standard) in compilers("wp1094_a_base_that_two_directives_bring_does_not_parse")
    {
        let ended = run.by(&compiler, standard, &ONLY);
        let at = format!("{} at {standard}: {}", compiler.name, ended.out);
        assert_eq!(items(&ended), [["plan", "unit_not_parsed"]], "{at}");
        assert_eq!(get_str(&ended.ran.summary, "stop_reason"), Some("conflicts"), "{at}");
        let [item] = rows(ended.conflicts.as_ref().unwrap(), "items") else { panic!("{at}") };
        let said = "this unit did not parse: m.cpp:5:46: reference to 'Box' is ambiguous";
        assert_eq!(get_str(item, "message"), Some(said), "{at}");
    }
}
