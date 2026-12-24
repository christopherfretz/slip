//! The other names of a friend that has the path of the old namespace (WP-718):
//! `friend int legacy::h<>(Arg);`. Behind the qualified name GCC does not look for
//! `Arg` in the namespace that holds the class, so each name that lookup finds at
//! the scope of a namespace has its path too. `migrate` builds and runs the
//! sources and the image with Clang and with each GCC of the host.
use std::fmt::Write as _;

use super::dependency_friend_programs::End::{Moves, Nothing, Stays, StaysAlone};
use super::dependency_friend_programs::check;
use super::dependency_friends::{MODES, OTHER_IMAGE, STANDARDS, assert_writes, migrate};
use super::*;

const TEMPLATE: &str =
    "namespace legacy { template <class V> int h(V) { return typename V::T().s; } }\n";

/// `legacy::Text` with this friend. Only the friend reads `s`, which is 7.
fn text(before: &str, friend: &str) -> String {
    format!(
        "namespace legacy {{ class Text; class Arg {{ public: typedef Text T; }}; {before}
class Text {{ friend {friend}; int s; public: Text() : s(7) {{}} }}; }}
"
    )
}

const CALL: &str = "int main() { return legacy::h(legacy::Arg()); }\n";

/// `spec/landed/migrate/WP-718.md` §2.1 (so every test of this file). The parameter
/// is another class than the one that has the friend. The second
/// program has the friend's path in its source: no edit of the friend's own name
/// is a sign that its other names need theirs.
#[test]
fn a_friends_parameter_has_a_path_whoever_wrote_the_friends_own() {
    let owned =
        [("op.h", &*format!("#pragma once\n#include \"dep/dep.h\"\n{}", text("", "int h<>(Arg)")))];
    for standard in STANDARDS {
        for options in MODES {
            let main = format!("#include \"op.h\"\n{CALL}");
            let run = migrate(standard, "name-header", TEMPLATE, &main, &owned, options);
            assert_writes(&run, standard, &[OTHER_IMAGE]);
            assert!(run.patch.contains("friend int legacy::h<>(::acme::Arg);"), "{}", run.patch);
        }
        for (tag, friend, image) in [
            ("written", "int legacy::h<>(Arg)", "friend int legacy::h<>(::acme::Arg);"),
            ("rooted", "int ::legacy::h<>(Arg)", "friend int ::legacy::h<>(::acme::Arg);"),
        ] {
            let main = text("", friend) + CALL;
            check(standard, &format!("name-{tag}"), TEMPLATE, &main, &[], [Moves(image); 3]);
        }
        // The friend of a class template names its function only where the class is
        // instantiated.
        for (tag, friend, image) in [
            ("template", "int h<>(Arg)", "friend int ::legacy::h<>(::acme::Arg);"),
            ("template-written", "int legacy::h<>(Arg)", "friend int legacy::h<>(::acme::Arg);"),
        ] {
            let main = text("", friend)
                .replace("class Text", "template <class Q> class Text")
                .replace("typedef Text T", "typedef Text<int> T")
                + CALL;
            check(standard, &format!("name-{tag}"), TEMPLATE, &main, &[], [Moves(image); 3]);
        }
    }
}

/// One friend each: what `legacy` declares for it, the friend, the call, and the
/// friend of the image. `$` is the number of the form, so that each has its own
/// class `Text$` and `Arg$`, whose `T` is that class.
const FORMS: &[(&str, &str, &str, &str)] = &[
    ("", "int h<>(const Arg$)", "h(Arg$())", "legacy::h<>(const ::acme::Arg$)"),
    ("", "int by_ref<>(const Arg$ &)", "by_ref(Arg$())", "legacy::by_ref<>(const ::acme::Arg$ &)"),
    ("inline Arg$ a$;", "int by_ptr<>(Arg$ *)", "by_ptr(&a$)", "legacy::by_ptr<>(::acme::Arg$ *)"),
    ("", "int h<>(Arg$::U)", "h(Arg$::U())", "legacy::h<>(::acme::Arg$::U)"),
    (
        "enum E$ { e$ };",
        "int h2<>(E$, Arg$)",
        "h2(e$, Arg$())",
        "legacy::h2<>(::acme::E$, ::acme::Arg$)",
    ),
    ("using Al$ = Arg$;", "int h<>(Al$)", "h(Arg$())", "legacy::h<>(::acme::Al$)"),
    ("typedef Arg$ Td$;", "int h<>(Td$)", "h(Arg$())", "legacy::h<>(::acme::Td$)"),
    (
        "template <class X> struct Box$ { typedef typename X::T T; };",
        "int h<>(Box$<Arg$>)",
        "h(Box$<Arg$>())",
        "legacy::h<>(::acme::Box$<::acme::Arg$>)",
    ),
    (
        "inline int take$(Arg$) { return 0; }",
        "int h2<>(int (*)(Arg$), Arg$)",
        "h2(&take$, Arg$())",
        "legacy::h2<>(int (*)(::acme::Arg$), ::acme::Arg$)",
    ),
    (
        "constexpr int N$ = 3; inline int three$[3];",
        "int h2r<>(int (&)[N$], Arg$)",
        "h2r(three$, Arg$())",
        "legacy::h2r<>(int (&)[::acme::N$], ::acme::Arg$)",
    ),
    (
        "enum { K$ = 3 }; inline int three$[3];",
        "int h2r<>(int (&)[K$], Arg$)",
        "h2r(three$, Arg$())",
        "legacy::h2r<>(int (&)[::acme::K$], ::acme::Arg$)",
    ),
    (
        "constexpr int fn$() { return 0; }",
        "int h2<>(decltype(fn$()), Arg$)",
        "h2(0, Arg$())",
        "legacy::h2<>(decltype(::acme::fn$()), ::acme::Arg$)",
    ),
    (
        "constexpr int N$ = 3;",
        "int h<>(Arg$) noexcept(N$ != 3)",
        "h(Arg$())",
        "legacy::h<>(::acme::Arg$) noexcept(::acme::N$ != 3)",
    ),
    (
        "",
        "Arg$ made<Arg$>(int)",
        "made<Arg$>(0).v",
        "friend ::acme::Arg$ legacy::made<::acme::Arg$>(int);",
    ),
    (
        "",
        "Arg$ legacy::made<Arg$>(int)",
        "made<Arg$>(0).v",
        "friend ::acme::Arg$ legacy::made<::acme::Arg$>(int);",
    ),
    (
        "",
        "auto same<>(Arg$) -> Arg$",
        "same(Arg$()).v",
        "legacy::same<>(::acme::Arg$) -> ::acme::Arg$;",
    ),
    ("", "int see<Arg$>(int)", "see<Arg$>(0)", "legacy::see<::acme::Arg$>(int)"),
    (
        "",
        "int see_both<Arg$>(Arg$)",
        "see_both<Arg$>(Arg$())",
        "legacy::see_both<::acme::Arg$>(::acme::Arg$)",
    ),
    ("", "int S::m<>(Arg$)", "S().m(Arg$())", "legacy::S::m<>(::acme::Arg$)"),
    ("typedef int Int$;", "int S::k(Int$)", "S().k(7)", "legacy::S::k(::acme::Int$)"),
    ("typedef int Int$;", "S::S(Int$)", "S(7).v", "legacy::S::S(::acme::Int$)"),
    ("typedef int Int$;", "int plain(Int$)", "plain(7)", "legacy::plain(::acme::Int$)"),
    ("", "int h2<>(Di, Arg$)", "h2(0, Arg$())", "legacy::h2<>(::legacy::Di, ::acme::Arg$)"),
    (
        "namespace n$ { struct In { typedef Text$ T; }; }",
        "int h<>(n$::In)",
        "h(n$::In())",
        "legacy::h<>(::acme::n$::In)",
    ),
    (
        "inline char fn$(int) { return 0; } inline int fn$(char) { return 0; }",
        "int h2<>(decltype(fn$(1)), Arg$)",
        "h2('a', Arg$())",
        "legacy::h2<>(decltype(::acme::fn$(1)), ::acme::Arg$)",
    ),
    ("", "int legacy::h<>(::legacy::Arg$)", "h(Arg$())", "legacy::h<>(::acme::Arg$)"),
];

const FORMS_DEP: &str = "namespace legacy {
typedef int Di;
template <class V> int h(V) noexcept(false) { return typename V::T().s; }
template <class V> int by_ref(const V &) { return typename V::T().s; }
template <class V> int by_ptr(V *) { return typename V::T().s; }
template <class V, class W> int h2(V, W) { return typename W::T().s; }
template <class V, class W> int h2r(V &, W) { return typename W::T().s; }
template <class V> V made(int) { return V(typename V::T().s); }
template <class V> auto same(V) -> V { return V(typename V::T().s); }
template <class V> int see(int) { return typename V::T().s; }
template <class V> int see_both(V) { return typename V::T().s; }
struct S { int v; explicit S(int i = 0) : v(i) {} template <class V> int m(V) { return typename V::T().s; } int k(int i) { return i; } };
inline int plain(int i) { return i; }
}
";

/// All forms in one file.
#[test]
fn every_name_of_a_friends_declarator_has_its_path() {
    let forms = FORMS.iter().map(|&(before, friend, call, image)| {
        let class = format!(
            "class Text$; struct Arg$ {{ typedef Text$ T; struct U {{ typedef Text$ T; }}; int v; explicit Arg$(int i = 0) : v(i) {{}} }};
{before}
class Text$ {{ friend {friend}; int s; public: Text$() : s(7) {{}} }};"
        );
        (class, call, image)
    });
    for standard in STANDARDS {
        for options in MODES {
            assert_friends(standard, "name-forms", FORMS_DEP, forms.clone(), options);
        }
    }
}

/// Friends whose other names lookup finds in the class, in its base, in the class
/// around it or in a template head, or that the global namespace holds (also where a
/// macro of the dependency writes the name), or that the friend declares: the
/// classes, the call and the friend of the image.
const PLAIN: &[(&str, &str, &str)] = &[
    ("class Text$ { friend int own<>(Text$ *); #", "own((Text$ *)0)", "legacy::own<>(Text$ *);"),
    (
        "class Text$ { friend int legacy::own<>(Text$ *); #",
        "own((Text$ *)0)",
        "legacy::own<>(Text$ *);",
    ),
    (
        "template <class Q> class Text$ { friend int legacy::own<>(Text$ *); #",
        "own((Text$<int> *)0)",
        "legacy::own<>(Text$ *);",
    ),
    (
        "class Text$ { public: struct M { typedef Text$ T; }; friend int h<>(M); private: #",
        "h(Text$::M())",
        "legacy::h<>(M);",
    ),
    (
        "class Text$; struct Base$ { struct M { typedef Text$ T; }; };
class Text$ : public Base$ { friend int h<>(M); #",
        "h(Base$::M())",
        "legacy::h<>(M);",
    ),
    (
        "struct O$ { class Text$; struct M { typedef Text$ T; }; class Text$ { friend int h<>(M); # };",
        "h(O$::M())",
        "legacy::h<>(M);",
    ),
    (
        "template <class Q> class Text$ { friend int legacy::h<>(Q); #\nstruct Arg$ { typedef Text$<Arg$> T; };",
        "h(Arg$())",
        "legacy::h<>(Q);",
    ),
    (
        "class Text$;\n}\nstruct G$ { typedef legacy::Text$ T; };\nnamespace legacy {
class Text$ { friend int h<>(G$); #",
        "h(G$())",
        "legacy::h<>(G$);",
    ),
    (
        "class Text$;\n}\nstruct Global { typedef legacy::Text$ T; };\nnamespace legacy {
class Text$ { friend int h<>(GLOBAL); #",
        "h(Global())",
        "legacy::h<>(GLOBAL);",
    ),
    (
        "class Text$ { friend int any<>(struct Tag$ *); #",
        "any((Tag$ *)0)",
        "legacy::any<>(struct Tag$ *);",
    ),
];

const PLAIN_DEP: &str = "#define GLOBAL Global
namespace legacy {
template <class V> int h(V) { return typename V::T().s; }
template <class V> int own(V *) { return V().s; }
template <class V> int any(V *) { return 7; }
}
";

/// The two plain kinds: a name of a class or of a template head, and a name that is
/// not in the namespace that moves. All in one file.
#[test]
fn a_name_that_the_class_scope_or_the_file_scope_finds_stays_as_written() {
    let forms = PLAIN.iter().map(|&(class, call, friend)| {
        (class.replace('#', "int s; public: Text$() : s(7) {} };"), call, friend)
    });
    for standard in STANDARDS {
        for options in MODES {
            assert_friends(standard, "name-plain", PLAIN_DEP, forms.clone(), options);
        }
    }
}

/// Migrates the numbered `forms` in one file. Each class moves, and the image has
/// its friend.
fn assert_friends<'a>(
    standard: &str,
    tag: &str,
    dependency: &str,
    forms: impl Iterator<Item = (String, &'a str, &'a str)>,
    options: &[&str],
) -> String {
    let mut owned = String::new();
    let mut calls = String::new();
    let mut friends = Vec::new();
    for (n, (form, call, friend)) in forms.enumerate() {
        let number = |text: &str| text.replace('$', &n.to_string());
        owned += &(number(&form) + "\n");
        writeln!(calls, "  if ({} != 7) return {};", number(call), 100 + n).unwrap();
        friends.push(number(friend));
    }
    let main = format!(
        "#include \"dep/dep.h\"\nnamespace legacy {{\n{owned}inline int all() {{\n{calls}  return 7;\n}}\n}}\nint main() {{ return legacy::all(); }}\n"
    );
    let run = migrate(standard, tag, dependency, &main, &[], options);
    assert_writes(&run, standard, &[OTHER_IMAGE]);
    let image = fs::read_to_string(run.root.join("image/m.cpp")).unwrap();
    for friend in friends {
        assert!(image.contains(&friend), "{standard} {options:?}: {friend}\n{image}");
    }
    image
}

/// The class is in a third namespace and stays there. It has `Arg` from a
/// using-declaration or a using-directive, and `Arg` moves.
#[test]
fn a_friend_of_a_class_in_a_third_namespace_has_the_path_of_its_parameter() {
    for (tag, using) in [("using", "using legacy::Arg;"), ("directive", "using namespace legacy;")]
    {
        let main = format!(
            "namespace other {{ class Text; }}
namespace legacy {{ class Arg {{ public: typedef other::Text T; }}; }}
namespace other {{ {using}
class Text {{ friend int legacy::h<>(Arg); int s; public: Text() : s(7) {{}} }}; }}
{CALL}"
        );
        for standard in STANDARDS {
            let moves = Moves("class Text { friend int legacy::h<>(::acme::Arg);");
            check(standard, &format!("name-third-{tag}"), TEMPLATE, &main, &[], [moves; 3]);
        }
    }
}

/// The friend is a specialization in a class template, and it returns an owned class
/// by value. Its first spelling is rooted, and `::acme::Arg ::legacy::made` names a
/// member of `Arg`. The class stays; the engine publishes nothing.
#[test]
fn known_limit_a_friend_of_a_class_template_that_returns_a_class() {
    let dep =
        "namespace legacy { template <class V> V made(int) { return V(typename V::T().s); } }\n";
    let main = "namespace legacy { template <class Q> class Text;
class Arg { public: typedef Text<int> T; int v; explicit Arg(int i = 0) : v(i) {} };
template <class Q> class Text { friend Arg made<Arg>(int); int s; public: Text() : s(7) {} }; }
int main() { return legacy::made<legacy::Arg>(0).v; }
";
    for standard in STANDARDS {
        let ends = [
            Nothing("rejected"),
            Stays,
            StaysAlone("class Text { friend ::acme::Arg made<::acme::Arg>(int);"),
        ];
        check(standard, "name-template-return", dep, main, &[], ends);
    }
}

/// Friends of owned functions and operators, which have no path. Their declarators
/// use what has none either: a macro of the dependency, an inline namespace, an
/// operator that ordinary lookup finds.
const ORDINARY: &[(&str, &str, &str)] = &[
    (
        "class Text$ { friend bool operator==(const Text$ &, const Text$ &); #
inline bool operator==(const Text$ &a, const Text$ &b) { return a.s == b.s; }",
        "7 * (Text$() == Text$())",
        "friend bool operator==(const Text$ &, const Text$ &);",
    ),
    (
        "class Arg {}; class Text$ { friend int operator+(ARG, const Text$ &); #
inline int operator+(Arg, const Text$ &t) { return t.s; }",
        "Arg() + Text$()",
        "friend int operator+(ARG, const Text$ &);",
    ),
    (
        "class Text$ { friend int own$(ARG); #\ninline int own$(Arg) { return Text$().s; }",
        "own$(Arg())",
        "friend int own$(ARG);",
    ),
    (
        "inline namespace n$ { struct G$ {}; inline char operator+(G$, G$) { return 0; } }
class Text$ { friend bool operator<(const Text$ &, G$) noexcept(noexcept(G$() + G$())); #
inline bool operator<(const Text$ &t, G$) noexcept(noexcept(G$() + G$())) { return t.s < 8; }",
        "7 * (Text$() < G$())",
        "friend bool operator<(const Text$ &, G$) noexcept(noexcept(G$() + G$()));",
    ),
    (
        "template <class Q> class Text$; template <class Q> int operator*(const Text$<Q> &, int);
template <class Q> class Text$ { friend int operator* <>(const Text$ &, int); #
template <class Q> int operator*(const Text$<Q> &t, int) { return t.s; }",
        "Text$<int>() * 1",
        "friend int operator* <>(const Text$ &, int);",
    ),
];

/// A friend whose name stays without a path never keeps its class.
#[test]
fn a_friend_that_stays_unqualified_moves_with_its_class() {
    let dep = &format!("#define ARG Arg\n{TEMPLATE}");
    let forms = ORDINARY.iter().map(|&(class, call, friend)| {
        (class.replace('#', "int s; public: Text$() : s(7) {} };"), call, friend)
    });
    for standard in STANDARDS {
        for options in MODES {
            let image = assert_friends(standard, "name-ordinary", dep, forms.clone(), options);
            assert!(!image.contains("legacy"), "{standard} {options:?}: {image}");
        }
    }
}

/// A friend that needs a path for a name and cannot have it: the class stays with
/// what it befriends. A macro of the dependency writes the name, or it is in an
/// inline or an unnamed namespace that the text does not name. The engine keeps
/// no class by itself and publishes nothing.
#[test]
fn known_limit_a_class_whose_friends_parameter_has_no_path_stays() {
    let ends = [Nothing("rejected"), Stays, Stays];
    let dep = &*format!("#define ARG Arg\n{TEMPLATE}");
    let nested = |space: &str, friend: &str| {
        format!(
            "namespace legacy {{ class Text; {space} {{ class Arg {{ public: typedef Text T; }}; }}
class Text {{ friend {friend}; int s; public: Text() : s(7) {{}} }}; }}
"
        )
    };
    for (tag, owned) in [
        ("macro", text("", "int h<>(ARG)")),
        ("macro-written", text("", "int legacy::h<>(ARG)")),
        ("inline", nested("inline namespace n", "int h<>(Arg)")),
        ("inline-written", nested("inline namespace n", "int legacy::h<>(Arg)")),
        ("unnamed", nested("namespace", "int h<>(Arg)")),
    ] {
        for standard in STANDARDS {
            check(standard, &format!("name-none-{tag}"), dep, &(owned.clone() + CALL), &[], ends);
        }
    }
}

/// An operator that only ordinary lookup finds has no path. The parameter moves.
#[test]
fn a_class_whose_friend_uses_an_operator_of_the_namespace_stays() {
    let dep = "namespace legacy { template <class V, class W> int h2(V, W) { return typename W::T().s; } }\n";
    let main = format!(
        "{}int main() {{ return legacy::h2('a', legacy::Arg()); }}\n",
        text(
            "}\nstruct G {};\nnamespace legacy { inline char operator+(G, G) { return 0; }",
            "int h2<>(decltype(G() + G()), Arg)"
        )
    );
    for standard in STANDARDS {
        let stays = StaysAlone("friend int h2<>(decltype(G() + G()), ::acme::Arg);");
        check(standard, "name-operator", dep, &main, &[], [stays; 3]);
    }
}

/// Two readers of one header find `Arg` in two scopes, so no one text is right for
/// both. The text of the source would satisfy Clang and not GCC. It is not
/// published: the class stays.
#[test]
fn a_name_that_two_readers_find_in_two_scopes_keeps_the_class() {
    let ends = [Nothing("rejected"), Stays, Stays];
    for (tag, name) in [("", "h"), ("-written", "legacy::h")] {
        let header = format!(
            "#pragma once\n#include \"dep/dep.h\"\nnamespace legacy {{ class Text;
#ifdef OWN
class Arg {{ public: typedef Text T; }};
#endif
class Text {{ friend int {name}<>(Arg); int s; public: Text() : s(7) {{}} }}; }}
"
        );
        let second = "namespace legacy { class Text; }\nstruct Arg { typedef legacy::Text T; };\n\
                      #include \"op.h\"\nint second() { return legacy::h(Arg()); }\n";
        let main = "#define OWN\n#include \"op.h\"\nint second();\n\
                    int main() { return second() == 7 ? legacy::h(legacy::Arg()) : 9; }\n";
        for standard in STANDARDS {
            let files = [("op.h", &*header), ("second.cpp", second)];
            check(standard, &format!("name-readers{tag}"), TEMPLATE, main, &files, ends);
        }
    }
}

/// Under a nested rule the names of the outer namespace are found from both sides
/// of the move, so a class moves although its friend has such a name where no edit
/// gives it a path: a macro of the dependency, an inline namespace that the text
/// does not name, an operator (WP-718 section 2.1).
#[test]
fn a_name_of_a_namespace_around_both_sides_stays_as_written() {
    let dep = "namespace a { typedef int Od; inline namespace i { typedef int Id; }
struct G {}; inline char operator+(G, G) { return 0; }
#define OD Od
namespace legacy {
template <class V> int m(OD, V *) { return V().s; }
template <class V> int k(Id, V *) { return V().s; }
template <class V> int o(decltype(G() + G()), V *) { return V().s; }
}}";
    let header = "#pragma once\n#include \"dep/dep.h\"\nnamespace a { namespace legacy {
class One { friend int m<>(OD, One *); int s; public: One() : s(1) {} };
class Two { friend int k<>(Id, Two *); int s; public: Two() : s(2) {} };
class Sum { friend int o<>(decltype(G() + G()), Sum *); int s; public: Sum() : s(4) {} };
}}\n";
    let main = "#include \"op.h\"\nint main() {
return a::legacy::m(1, (a::legacy::One *)0) + a::legacy::k(1, (a::legacy::Two *)0)
+ a::legacy::o('a', (a::legacy::Sum *)0); }\n";
    // The friend of a class that stays has no edit.
    let moved = [
        "class One { friend int a::legacy::m<>(OD, One *); int s; public: One() : s(1) {} };",
        "class Two { friend int a::legacy::k<>(Id, Two *); int s; public: Two() : s(2) {} };",
        "class Sum { friend int a::legacy::o<>(decltype(G() + G()), Sum *); int s; public: Sum() : s(4) {} };",
    ];
    for standard in STANDARDS {
        for mode in MODES {
            let options = [&["--from", "a::legacy", "--to", "a::acme"], mode].concat();
            let run = migrate(standard, "name-around", dep, main, &[("op.h", header)], &options);
            assert_writes(&run, &format!("{standard} {mode:?}"), &moved);
        }
    }
}
