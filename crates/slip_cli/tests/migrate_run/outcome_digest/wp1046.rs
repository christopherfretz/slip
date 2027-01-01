//! WP-1046, `docs/wp/WP-1046.md`: what the front end's outcome digest does not know of a
//! reader because a declaration has no key. The programs are reduced from real code. Each
//! `gap_` test pins an end that a key would turn into the end of the program beside it.
//! WP-1060, `docs/wp/WP-1060.md`: an instance whose argument is an internal variable has one.
use super::super::emitted_images::gccs;
use super::super::equal_undecided::value;
use super::wp982::{Run, published, refused_beside};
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

/// It returns 0 before and after, and in the published file `legacy` is `acme` everywhere.
fn equal(tag: &str, main: &str) {
    ends(tag, main, |ended, compiler, standard| {
        published(ended, compiler, standard, [0, 0]);
        assert_eq!(ended.table("accepted", "equal"), 1, "{tag}: {}", ended.out);
        let [source, image] = ["src", "image"]
            .map(|tree| fs::read_to_string(ended.ran.root.join(tree).join("m.cpp")).unwrap());
        assert_eq!(image, source.replace("legacy", "acme"), "{tag}: {}", ended.ran.at);
    });
}

const UNNAMED: [&str; 3] = [
    "image: Unkeyable(UnnamedClass)",
    "source: RefersToUnkeyable(UnnamedClass)",
    "source: Unkeyable(UnnamedClass)",
];
const ORDER: &str = "source: NotCovered(order of early names without a key)";

/// The type of a variable at namespace scope has no name. It is keyed by the variable, and it
/// does not matter whether the variable moves (WP-1078).
#[test]
fn wp1046_an_unnamed_class_at_namespace_scope_is_keyed_by_its_variable() {
    const USE: &str = "namespace legacy { void reset() { slot[1].n = 0; } }
int main() { legacy::reset(); return legacy::g() - 7; }\n";
    let of = |decl: &str| format!("{decl}\n{USE}");
    equal("unnamed", &of("static struct { int n; } slot[2];"));
    equal("unnamed-inside", &of("namespace { struct { int n; } slot[2]; }"));
    equal("unnamed-moves", &of("namespace legacy { static struct { int n; } slot[2]; }"));
    equal("named", &of("static struct Slot { int n; } slot[2];"));
    equal("named-by-typedef", &of("typedef struct { int n; } Slot; static Slot slot[2];"));
    equal(
        "unnamed-member",
        &of("struct Own { struct { int n; } slot[2]; }; static Own own;
static auto &slot = own.slot;"),
    );
}

/// The type has no key where one of its members is the first to declare a class.
#[test]
fn gap_wp1078_an_unnamed_class_that_first_declares_another_has_no_key() {
    const USE: &str = "namespace legacy { void reset() { slot[1].n = 0; } }
int main() { legacy::reset(); return legacy::g() - 7; }\n";
    let of = |decl: &str| format!("{decl}\n{USE}");
    unknown("first", &of("static struct { struct Q *q; int n; } slot[2];"), &UNNAMED);
    equal("not-first", &of("struct Q; static struct { struct Q *q; int n; } slot[2];"));
}

/// An enumeration is named by its first enumerator. One that has none is like a class.
#[test]
fn wp1046_an_unnamed_enumeration_without_enumerators_is_keyed_by_its_variable() {
    let of = |list: &str| {
        format!(
            "static enum : int {{ {list} }} mode;
int main() {{ return legacy::g() - 7 + int(mode); }}\n"
        )
    };
    equal("enum-empty", &of(""));
    equal("enum", &of("First"));
}

/// The argument of a template is a variable with internal linkage. An instance of the
/// template has a key, which has the variable's in it. It does not matter whether the
/// variable moves.
#[test]
fn wp1046_a_template_argument_that_is_an_internal_variable_has_a_key() {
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
    equal("argument", &of("static constexpr"));
    equal("argument-const", &of("constexpr"));
    equal("argument-external", &of("inline constexpr"));
    let stays = |arg: &str, get: &str| {
        format!("{arg}\n{get}\nint main() {{ return get<half>() - 16 + legacy::g() - 7; }}\n")
    };
    let by_reference = "template <int &P> int get() { return P; }";
    equal("argument-stays", &stays("static int half = 16;", by_reference));
    equal("argument-stays-external", &stays("int half = 16;", by_reference));
    equal(
        "argument-function",
        &stays(
            "static int half() { return 16; }",
            "template <int (*P)()> int get() { return P(); }",
        ),
    );
}

/// The argument is another internal variable after the move. A read-only macro names it, so
/// no edit can qualify the name: it finds `legacy::k` before, and `acme::k` where the caller
/// is then. The records list the reader for that, and an equal digest would overrule them
/// (WP-979). It is different, so nothing is published.
#[test]
fn wp1060_an_argument_that_becomes_another_internal_variable_is_refused() {
    let dep = "#pragma once
namespace legacy { static constexpr int k = 16; }
namespace acme { static constexpr int k = 32; }
#define GET_K() get<k>()\n";
    let main = "#include \"dep/dep.h\"
namespace legacy {
template <const int &P> int get() { return P; }
int use() { return GET_K(); }
}
int main() { return legacy::use() - 16; }\n";
    let run = Run { tag: "wp1060-another", dep, main, policy: "", more: &[] };
    let gccs = gccs("wp1060").into_iter().map(|gcc| (gcc, "gnu++23"));
    for (compiler, standard) in std::iter::once((clang(), "c++17")).chain(gccs) {
        let ended = run.by(&compiler, standard, &ONLY);
        let at = format!("{} at {standard}: {}", compiler.name, ended.out);
        refused_beside(&ended, &ONLY, &["Changed", "DerivedChanged"]);
        for item in rows(ended.conflicts.as_ref().unwrap(), "items") {
            let reader = get_str(get_field(item, "readers").unwrap(), "witness").unwrap();
            assert!(reader.ends_with("/src/m.cpp"), "{at}: {item:?}");
            for record in records(item) {
                assert!(get_str(record, "entity").unwrap().contains("legacy::use()"), "{at}");
            }
        }
        assert_eq!(ended.table("refused", "different"), 1, "{at}");
        assert_eq!(ended.reasons(), ["LiveOnOneSide"], "{at}");
        // The image that is refused builds, and returns something else.
        let image = ended.ran.root.join("by-hand");
        fs::create_dir_all(image.join("dep")).unwrap();
        fs::write(image.join("dep/dep.h"), dep).unwrap();
        fs::write(image.join("m.cpp"), main.replace("legacy", "acme")).unwrap();
        let values = [&ended.ran.root.join("src"), &image]
            .map(|tree| value(&compiler, standard, tree, "-O0"));
        assert_eq!(values, [0, 16], "{at}");
    }
}

/// Two instances of a `constexpr` function have internal linkage, no key and no use at run
/// time. Their names are taken in an order that the digest cannot tell then. Two unnamed
/// classes that have no key lead to it. Two internal variables as the arguments do not: they
/// have a key, and so has what is made of them.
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
    equal("order", &of("static constexpr", two));
    let one = "legacy::get<legacy::half>() - 16";
    equal("order-of-one", &of("static constexpr", one));
    equal("order-external", &of("inline constexpr", two));

    let of = |one: &str, two: &str| {
        format!(
            "static struct {one} int n; }} one;
static struct {two} int n; }} two;
int main() {{ return std::move(one).n + std::move(two).n + legacy::g() - 7; }}\n"
        )
    };
    let first = of("{ struct Q *q;", "{ struct R *r;");
    unknown("order-unnamed", &first, &[&[ORDER][..], &UNNAMED].concat());
    equal("order-by-variable", &of("{", "{"));
    equal("order-named", &of("One {", "Two {"));
}
