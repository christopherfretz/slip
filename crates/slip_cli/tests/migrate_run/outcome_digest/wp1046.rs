//! WP-1046, `docs/wp/WP-1046.md`: what the front end's outcome digest does not know of a
//! reader because a declaration has no key. The programs are reduced from real code. Each
//! `gap_` test pins an end that a key would turn into the end of the program beside it.
use super::super::emitted_images::gccs;
use super::wp982::{Run, published};
use super::*;

/// What each program needs besides its own lines.
const MOVE: &str = "namespace std {
template <class T> constexpr T &&move(T &t) noexcept { return static_cast<T &&>(t); }
}
struct Sem { int bits; };
namespace legacy { inline int g() { return 7; } }\n";

/// Runs `main` at C++17 with Clang and at gnu++23 with each GCC that is there.
fn ends(tag: &str, main: &str, check: impl Fn(&Ended, &Compiler, &str)) {
    let main = format!("{MOVE}{main}");
    let tag = format!("wp1046-{tag}");
    let run = Run { tag: &tag, dep: "", main: &main, policy: "", more: &[] };
    let gccs = gccs("wp1046").into_iter().map(|gcc| (gcc, "gnu++23"));
    for (compiler, standard) in std::iter::once((clang(), "c++17")).chain(gccs) {
        check(&run.by(&compiler, standard, &ONLY), &compiler, standard);
    }
}

/// The records accept the reader. The digest does not know it, for `reasons`.
fn unknown(tag: &str, main: &str, reasons: &[&str]) {
    ends(tag, main, |ended, compiler, standard| {
        refused_for(ended, "digest_unknown", "unknown");
        let at = format!("{tag}, {} at {standard}: {}", compiler.name, ended.out);
        assert_eq!(ended.reasons(), reasons, "{at}");
        assert_eq!(ended.table("accepted", "unknown"), 1, "{at}");
    });
}

/// It returns 0 before and after.
fn equal(tag: &str, main: &str) {
    ends(tag, main, |ended, compiler, standard| {
        published(ended, compiler, standard, [0, 0]);
        assert_eq!(ended.table("accepted", "equal"), 1, "{tag}: {}", ended.out);
    });
}

const UNNAMED: [&str; 3] = [
    "image: Unkeyable(UnnamedClass)",
    "source: RefersToUnkeyable(UnnamedClass)",
    "source: Unkeyable(UnnamedClass)",
];
const UNSUPPORTED: [&str; 3] = [
    "image: Unkeyable(Unsupported)",
    "source: RefersToUnkeyable(Unsupported)",
    "source: Unkeyable(Unsupported)",
];
const ORDER: &str = "source: NotCovered(order of early names without a key)";

/// The type of a variable at namespace scope has no name. It does not matter whether the
/// variable moves.
#[test]
fn gap_wp1046_an_unnamed_class_at_namespace_scope_has_no_key() {
    const USE: &str = "namespace legacy { void reset() { slot[1].n = 0; } }
int main() { legacy::reset(); return legacy::g() - 7; }\n";
    let of = |decl: &str| format!("{decl}\n{USE}");
    unknown("unnamed", &of("static struct { int n; } slot[2];"), &UNNAMED);
    unknown("unnamed-inside", &of("namespace { struct { int n; } slot[2]; }"), &UNNAMED);
    unknown(
        "unnamed-moves",
        &of("namespace legacy { static struct { int n; } slot[2]; }"),
        &UNNAMED,
    );
    equal("named", &of("static struct Slot { int n; } slot[2];"));
    equal("named-by-typedef", &of("typedef struct { int n; } Slot; static Slot slot[2];"));
    equal(
        "unnamed-member",
        &of("struct Own { struct { int n; } slot[2]; }; static Own own;
static auto &slot = own.slot;"),
    );
}

/// An enumeration is named by its first enumerator. One that has none is like a class.
#[test]
fn gap_wp1046_an_unnamed_enumeration_without_enumerators_has_no_key() {
    let of = |list: &str| {
        format!(
            "static enum : int {{ {list} }} mode;
int main() {{ return legacy::g() - 7 + int(mode); }}\n"
        )
    };
    unknown("enum-empty", &of(""), &UNNAMED);
    equal("enum", &of("First"));
}

/// The argument of a template is a variable with internal linkage. An instance of the
/// template has no key then, though the variable has one. A function as the argument has.
#[test]
fn gap_wp1046_a_template_argument_that_is_an_internal_variable_has_no_key() {
    let of = |half: &str| {
        format!(
            "namespace legacy {{
{half} Sem half = {{16}};
struct Float {{ template <const Sem &S> int get() const; int use() const; }};
template <const Sem &S> int Float::get() const {{ return S.bits; }}
int Float::use() const {{ return get<half>(); }}
}}
int main() {{ return legacy::Float().use() - 16; }}\n"
        )
    };
    unknown("argument", &of("static constexpr"), &UNSUPPORTED);
    unknown("argument-const", &of("constexpr"), &UNSUPPORTED);
    equal("argument-external", &of("inline constexpr"));
    let stays = |arg: &str, get: &str| {
        format!("{arg}\n{get}\nint main() {{ return get<half>() - 16 + legacy::g() - 7; }}\n")
    };
    let by_reference = "template <int &P> int get() { return P; }";
    unknown("argument-stays", &stays("static int half = 16;", by_reference), &UNSUPPORTED);
    equal("argument-stays-external", &stays("int half = 16;", by_reference));
    equal(
        "argument-function",
        &stays(
            "static int half() { return 16; }",
            "template <int (*P)()> int get() { return P(); }",
        ),
    );
}

/// Two instances of a `constexpr` function have internal linkage, no key and no use at run
/// time. Their names are taken in an order that the digest cannot tell then. Either of the
/// two declarations without a key leads to it.
#[test]
fn gap_wp1046_the_order_of_two_early_names_without_a_key_is_unknown() {
    let of = |half: &str, sum: &str| {
        format!(
            "namespace legacy {{
{half} Sem half = {{16}}, full = {{32}};
template <const Sem &S> int get() {{
  auto same = [](int bits) {{ return bits; }};
  return std::move(same)(S.bits);
}}
}}
int main() {{ return {sum}; }}\n"
        )
    };
    let two = "legacy::get<legacy::half>() + legacy::get<legacy::full>() - 48";
    unknown("order", &of("static constexpr", two), &[&[ORDER][..], &UNSUPPORTED].concat());
    let one = "legacy::get<legacy::half>() - 16";
    unknown("order-of-one", &of("static constexpr", one), &UNSUPPORTED);
    equal("order-external", &of("inline constexpr", two));

    let of = |one: &str, two: &str| {
        format!(
            "static struct {one} {{ int n; }} one;
static struct {two} {{ int n; }} two;
int main() {{ return std::move(one).n + std::move(two).n + legacy::g() - 7; }}\n"
        )
    };
    unknown("order-unnamed", &of("", ""), &[&[ORDER][..], &UNNAMED].concat());
    equal("order-named", &of("One", "Two"));
}
