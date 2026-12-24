//! Images that the view of a class would accept, and that change the value of
//! a program (`spec/digest.md` §2.5). A move puts `legacy` into `acme`, which
//! a dependency opens as well. Where a namespace of the lookup holds a
//! function by the end of the unit, it is written from its own view.
//!
//! The front end decides a check where the program first needs it. GCC can
//! decide it at the end of the unit, or look a name up behind an operand that
//! failed. So a function that the front end's lookup did not find, or did not
//! reach, still counts for GCC. Clang's value stays in most programs, and
//! GCC's goes from 7 to the one stated.
//!
//! The other tests have right images: those that the rule accepts, and those
//! that it refuses, which is a stated limit.

use super::associated_namespace_view::Expect::{Attempt, Same, Wrong, WrongGcc};
use super::associated_namespace_view::{Expect, Program, check_at, moved};

const ALL: [&str; 3] = ["c++17", "c++20", "c++23"];

/// `K<int>` defines `flag`, which is declared before. `Any` takes everything.
const PRELUDE: &str = "struct Tag { };
constexpr int flag(Tag);
template <class T> struct K { friend constexpr int flag(Tag) { return 1; } };
int sink(...);
struct Any { template <class T> constexpr Any(const T &) { } };
template <class T> struct Box { };
";
/// `acme` holds a function. Trying it defines `flag`.
const SEEN: &str = "namespace acme { int hit(const K<int> &); }\n";
const CLASS: &str = "namespace legacy { struct E { int v; }; }\n";
/// The value is 50 if something defined `flag`.
const VALUE: &str = "constexpr int x = X<legacy::E>::v;
constexpr int value = __builtin_constant_p(flag(Tag{})) ? 50 : x;
int main() { return value; }
";

/// `X<T>::v` is 9 if `expression` can be formed, else 7.
fn partial(expression: &str) -> String {
    format!(
        "template <class T, class U = void> struct X {{ static constexpr int v = 7; }};
template <class T> struct V {{ using type = void; }};
template <class T> struct X<T, typename V<decltype({expression})>::type> \
{{ static constexpr int v = 9; }};
"
    )
}

/// A unit that asks for `f(legacy::E{})`, and includes the dependency a second
/// time behind it.
struct Late<'a> {
    name: &'a str,
    /// What the check asks.
    asked: &'a str,
    /// What the first inclusion declares before the check.
    first: &'a str,
    /// What uses the check, and how the unit calls it.
    user: [&'a str; 2],
    /// What the unit declares before it calls that.
    owned: &'a str,
    /// What the second inclusion declares.
    second: &'a str,
}

/// GCC instantiates a function at the end of the unit.
const LATE: Late<'static> = Late {
    name: "",
    asked: "hit(T())",
    first: "",
    user: [FUNCTION, "f(legacy::E{})"],
    owned: "",
    second: "namespace acme { int hit(Any); }",
};
const FUNCTION: &str = "template <class T> constexpr int f(T) { return X<T>::v; }";

impl Late<'_> {
    fn program(self, expect: Expect) -> Program {
        let Late { name, asked, first, user: [user, call], owned, second } = self;
        let check = partial(asked);
        let dep =
            format!("#ifndef SECOND\n{PRELUDE}{first}\n{check}{user}\n#else\n{second}\n#endif\n");
        let source = format!(
            "{CLASS}{owned}int run() {{ return {call}; }}
#define SECOND
#include \"dep/{name}.h\"
int main() {{ return run(); }}
"
        );
        moved(name, dep, source, expect)
    }
}

/// A function that is declared behind the lookup, by what uses the check.
#[test]
fn a_function_declared_after_the_lookup_is_refused_however_the_check_is_used() {
    let nested = "template <class T> constexpr int g(T) { return X<T>::v; }
template <class T> constexpr int f(T t) { return g(t); }";
    let member = "template <class T> struct S { constexpr int f() const { return X<T>::v; } };";
    let template = "struct M { template <class T> constexpr int f(T) const { return X<T>::v; } };";
    let friend = "template <class T> struct S { friend constexpr int f(S) { return X<T>::v; } };";
    let conversion =
        "template <class T> struct S { constexpr operator int() const { return X<T>::v; } };";
    let user = |name, user| Late { name, user, ..LATE }.program(WrongGcc(9));
    let explicit = "template int f<legacy::E>(legacy::E);\n";
    let equal = "namespace acme { bool operator==(Any, Any); }";
    let two = "namespace other { template <class T> struct O { }; }\nusing other::O;\n";
    let programs = [
        Late { name: "function", ..LATE }.program(WrongGcc(9)),
        Late { name: "comparison", asked: "T() == T()", second: equal, ..LATE }
            .program(WrongGcc(9)),
        user("nested", [nested, "f(legacy::E{})"]),
        user("member", [member, "S<legacy::E>{}.f()"]),
        user("member_template", [template, "M{}.f(legacy::E{})"]),
        user("friend", [friend, "f(S<legacy::E>{})"]),
        user("conversion", [conversion, "S<legacy::E>{}"]),
        user("address", [FUNCTION, "(&f<legacy::E>)(legacy::E{})"]),
        Late { name: "explicit", owned: explicit, ..LATE }.program(WrongGcc(9)),
        // `other` and the namespace of `legacy::E` are both looked up.
        Late { name: "two_namespaces", first: two, user: [FUNCTION, "f(O<legacy::E>{})"], ..LATE }
            .program(WrongGcc(9)),
    ];
    check_at(&ALL, "late-users", &programs, "");

    // Clang decides the check at the end as well.
    let plain = "template <class T> int f(T) { return X<T>::v; }";
    let plain = Late { name: "plain", user: [plain, "f(legacy::E{})"], ..LATE };
    let destructor = "template <class T> struct S { int *p; constexpr S(int *q) : p(q) { } \
                      ~S() { *p = X<T>::v; } };";
    let call = "[] { int r = 0; { S<legacy::E> s(&r); } return r; }()";
    let destructor = Late { name: "destructor", user: [destructor, call], ..LATE };
    check_at(&ALL, "late-plain", &[plain.program(Wrong(9)), destructor.program(Wrong(9))], "");

    let member = "template <class T> struct S \
                  { constexpr virtual int f() const { return X<T>::v; } };";
    let member = Late { name: "virtual", user: [member, "S<legacy::E>{}.f()"], ..LATE };
    check_at(&ALL[1..], "late-virtual", &[member.program(WrongGcc(9))], "");
}

/// A function that is declared behind the lookup, by how it gets into the
/// namespace.
#[test]
fn a_function_declared_after_the_lookup_is_refused_however_it_is_declared() {
    let hidden = "namespace acme { struct H { friend int hit(Any); }; }\n";
    let visible = "namespace acme { int hit(Any); }";
    let of_template = "namespace acme { template <class T> struct R \
                       { friend int hit(Any) { return 1; } }; }\n";
    let instantiated = "template struct acme::R<int>;\nnamespace acme { int hit(Any); }";
    let by = |name, first, second| Late { name, first, second, ..LATE }.program(WrongGcc(9));
    let programs = [
        by("template", "", "namespace acme { template <class T> int hit(T); }"),
        by("inline_namespace", "", "namespace acme { inline namespace v1 { int hit(Any); } }"),
        by(
            "two_inline_namespaces",
            "",
            "namespace acme { inline namespace v1 { inline namespace v2 { int hit(Any); } } }",
        ),
        by(
            "using_declaration",
            "",
            "namespace more { int hit(Any); }\nnamespace acme { using more::hit; }",
        ),
        by("global_using_declaration", "", "int hit(Any);\nnamespace acme { using ::hit; }"),
        by("extern_c", "", "namespace acme { extern \"C\" { int hit(Any); } }"),
        by("linkage_block", "", "extern \"C++\" { namespace acme { int hit(Any); } }"),
        // Nothing finds a hidden friend, until the namespace declares it.
        by("friend", "", "namespace acme { struct H { friend int hit(Any); }; int hit(Any); }"),
        by("friend_made_visible", hidden, visible),
        by("friend_of_a_template", of_template, instantiated),
    ];
    check_at(&ALL, "late-ways", &programs, "");
}

/// A function that is looked up behind an operand that failed. The front end
/// stops at the operand, and GCC goes on.
#[test]
fn a_function_behind_a_failed_operand_is_refused() {
    let wrap = "template <class U> auto wrap(U u) -> decltype(hit(u));\n";
    let hit = "template <class U> using al = decltype(hit(U()));\n";
    let miss = "template <class U> using al = decltype(miss(U()));\n";
    let extern_c = "namespace acme { extern \"C\" { int hit(const K<int> &); } }\n";
    let inline = "namespace acme { inline namespace v1 { int hit(const K<int> &); } }\n";
    let using =
        "namespace more { int hit(const K<int> &); }\nnamespace acme { using more::hit; }\n";
    let programs = [
        ("sum", "", SEEN, "miss(T()) + hit(T())"),
        ("comparison", "", SEEN, "(T() == T()) + hit(T())"),
        ("call", wrap, SEEN, "miss(T()) + wrap(T())"),
        ("alias", hit, SEEN, "miss(T()) + al<T>()"),
        ("argument_after_alias", miss, SEEN, "sink(al<T>(), hit(T()))"),
        ("argument", "", SEEN, "sink(miss(T()), hit(T()))"),
        ("construction", "", SEEN, "int(miss(T())) + int(hit(T()))"),
        ("condition", "", SEEN, "miss(T()) ? hit(T()) : 0"),
        ("third", "", SEEN, "miss(T()) + T() + hit(T())"),
        ("third_of_comma", "", SEEN, "flag(Tag{}) , miss(T()) , hit(T())"),
        ("third_argument", "", SEEN, "sink(miss(T()), T(), hit(T()))"),
        ("extern_c", "", extern_c, "miss(T()) + hit(T())"),
        ("inline_namespace", "", inline, "miss(T()) + hit(T())"),
        ("using_declaration", "", using, "miss(T()) + hit(T())"),
    ];
    let programs = programs.map(|(name, first, acme, asked)| {
        let dep = format!("{PRELUDE}{first}{acme}{}", partial(asked));
        moved(name, dep, format!("{CLASS}{VALUE}"), WrongGcc(50))
    });
    check_at(&ALL, "operand", &programs, "");

    let clause = "template <class T> constexpr int h(int) \
                  requires requires { miss(T()) + hit(T()); } { return 9; }
template <class T> constexpr int h(...) { return 7; }
template <class T> struct X { static constexpr int v = h<T>(0); };
";
    let concept = "template <class T> concept A = requires { miss(T()) + hit(T()); };
template <class T> struct X { static constexpr int v = A<T> ? 9 : 7; };
";
    let programs = [("requires_clause", clause), ("concept", concept)].map(|(name, check)| {
        let dep = format!("{PRELUDE}{SEEN}{check}");
        moved(name, dep, format!("{CLASS}{VALUE}"), WrongGcc(50))
    });
    check_at(&ALL[1..], "operand-constraint", &programs, "");
}

/// A comparison of two enumerators is built in, and the check fails behind it.
/// GCC looks the operator up.
fn operators(acme: impl Fn(&str) -> String, expect: Expect) -> [Vec<Program>; 2] {
    let mut programs = [Vec::new(), Vec::new()];
    let binary = [
        ("eq", "=="),
        ("ne", "!="),
        ("lt", "<"),
        ("gt", ">"),
        ("le", "<="),
        ("ge", ">="),
        ("comma", ","),
        ("spaceship", "<=>"),
        ("and_and", "&&"),
        ("or_or", "||"),
        ("plus", "+"),
        ("minus", "-"),
        ("times", "*"),
        ("divide", "/"),
        ("modulo", "%"),
        ("and", "&"),
        ("or", "|"),
        ("xor", "^"),
        ("shift_left", "<<"),
        ("shift_right", ">>"),
    ];
    let unary =
        [("address", "&"), ("not", "!"), ("negate", "-"), ("plus", "+"), ("complement", "~")];
    let mut add = |scoped: bool, name: String, operator: &str, operands: [&str; 2]| {
        let [asked, parameters] = operands;
        let kind = if scoped { "enum class" } else { "enum" };
        let include = if operator == "<=>" { "#include <compare>\n" } else { "" };
        let hit = acme(&format!("bool operator{operator}({parameters});"));
        let dep = format!(
            "{include}{PRELUDE}template <class T> T &lv();
{hit}template <class... T> struct V {{ using type = void; }};
template <class T, class U = void> struct X {{ static constexpr int v = 7; }};
template <class T> struct X<T, typename V<decltype({asked}), typename Box<T>::nope>::type> \
{{ static constexpr int v = 9; }};
"
        );
        let source = format!("namespace legacy {{ {kind} E {{ a }}; }}\n{VALUE}");
        let name = format!("{}_{name}", if scoped { "scoped" } else { "plain" });
        // C++17 has no `<=>`.
        programs[usize::from(operator == "<=>")].push(moved(&name, dep, source, expect));
    };
    for scoped in [true, false] {
        // The first eight take a scoped enumeration, and `&`.
        for (name, operator) in &binary[..if scoped { 8 } else { binary.len() }] {
            let asked = format!("lv<T>() {operator} lv<T>()");
            add(scoped, (*name).to_owned(), operator, [&asked, "const K<int> &, const K<int> &"]);
        }
        for (name, operator) in &unary[..if scoped { 1 } else { unary.len() }] {
            let asked = format!("{operator}lv<T>()");
            add(scoped, format!("unary_{name}"), operator, [&asked, "const K<int> &"]);
        }
    }
    programs
}

/// Every operator that an enumeration has built in.
#[test]
fn an_operator_of_the_destination_beside_a_built_in_one_is_refused() {
    let acme = |operator: &str| format!("namespace acme {{ {operator} }}\n");
    let [programs, spaceship] = operators(acme, WrongGcc(50));
    assert_eq!([programs.len(), spaceship.len()], [32, 2]);
    check_at(&ALL, "operators", &programs, "");
    check_at(&ALL[1..], "spaceship", &spaceship, "");
}

/// A right image, refused. A stated limit: the front end chose the built-in
/// operator, and such a lookup keeps the namespace's own view. Without that
/// clause the images of the test above are still refused, for the function.
#[test]
fn a_built_in_operator_beside_an_empty_destination_is_refused() {
    let [programs, spaceship] = operators(|_| "namespace acme { }\n".to_owned(), Attempt);
    check_at(&ALL, "operators-empty", &programs, "");
    check_at(&ALL[1..], "spaceship-empty", &spaceship, "");
}

/// More using-directives than the front end follows, so it does not say which
/// lead to a declaration.
fn deep_directives() -> String {
    let mut text = "namespace z { struct Q { }; int hit(Q); }
namespace a18 { using namespace z; } namespace b18 { using namespace z; }
"
    .to_owned();
    for n in (0..18).rev() {
        for name in ["a", "b"] {
            text += &DIRECTIVES
                .replace("NAME", &format!("{name}{n}"))
                .replace("NEXT", &(n + 1).to_string());
        }
    }
    text + "using namespace a0; using namespace b0;\n"
}
const DIRECTIVES: &str = "namespace NAME { using namespace aNEXT; using namespace bNEXT; }\n";

/// A lookup whose routes the front end did not list in full. With a function
/// in `acme` the value changes for every compiler. Without one the image is
/// right and refused too, a stated limit.
#[test]
fn a_lookup_with_routes_that_are_not_known_is_refused() {
    let probe = "extern \"C\" [[gnu::weak]] int probe();
template <class T> struct W { friend int probe() { return 1; } };
";
    let source = "namespace legacy { struct E { int v; }; }
constexpr int x = X<legacy::E>::v;
int main() { int (*volatile p)() = probe; return p ? 50 : x; }
";
    let check = partial("hit(T())");
    let directives = deep_directives();
    let programs = [
        ("empty", "namespace acme { }\n", Attempt),
        ("function", "namespace acme { int hit(const W<int> &); }\n", Wrong(50)),
    ]
    .map(|(name, acme, expect)| {
        let dep = format!("{PRELUDE}{directives}{probe}{acme}{check}");
        moved(name, dep, source.to_owned(), expect)
    });
    check_at(&ALL, "routes-unknown", &programs, "");
}

/// Right images that are refused. A stated limit: the lookup selected a
/// function and the check failed behind it, or a function of the namespace can
/// be found by nobody, or has another name.
#[test]
fn a_right_image_with_a_selected_or_an_unrelated_function_is_refused() {
    let empty = "namespace acme { }\n";
    let friend = "namespace acme { struct H { friend int hit(const K<int> &) { return 1; } }; }\n";
    let programs = [
        ("selected", empty, "(sink(T()), typename Box<T>::nope())"),
        ("hidden_friend", friend, "miss(T()) + hit(T())"),
        ("other_function", "namespace acme { int other(int); }\n", "miss(T()) + hit(T())"),
    ]
    .map(|(name, acme, asked)| {
        let dep = format!("{PRELUDE}{acme}{}", partial(asked));
        moved(name, dep, format!("{CLASS}{VALUE}"), Attempt)
    });
    check_at(&ALL, "limits", &programs, "");

    let friend = "namespace acme { struct H { friend int hit(Any) { return 1; } }; }";
    let friend = Late { name: "late_hidden_friend", second: friend, ..LATE };
    check_at(&ALL, "limits-late", &[friend.program(Attempt)], "");
}

/// Right images that are verified: no namespace of the lookup holds a
/// function, whatever else the dependency declares.
#[test]
fn a_destination_without_a_function_is_verified() {
    let types = "namespace acme { struct Q { }; enum class C { a }; using I = int; }\n";
    let extern_c = "namespace acme { extern \"C\" { struct Q { int a; }; typedef int I; } }\n";
    let nested = "namespace acme { namespace detail { int hit(const K<int> &); } }\n";
    let using = "struct Q0 { };\nnamespace acme { using ::Q0; }\n";
    let directive = "namespace more { int hit(const K<int> &); }
namespace acme { using namespace more; }
";
    let programs = [
        ("empty", "namespace acme { }\n"),
        ("types", types),
        ("extern_c_types", extern_c),
        ("function_of_a_nested_namespace", nested),
        ("using_declaration_of_a_type", using),
        ("using_directive", directive),
    ]
    .map(|(name, acme)| {
        let dep = format!("{PRELUDE}{acme}{}", partial("miss(T()) + hit(T())"));
        moved(name, dep, format!("{CLASS}{VALUE}"), Same)
    });
    check_at(&ALL, "no-function", &programs, "");

    let late = |name, second| Late { name, second, ..LATE }.program(Same);
    let programs = [
        late("late_nothing", "namespace acme { }"),
        late("late_nested", "namespace acme { namespace v3 { int hit(Any); } }"),
        late(
            "late_directive",
            "namespace more { int hit(Any); }\nnamespace acme { using namespace more; }",
        ),
    ];
    check_at(&ALL, "no-function-late", &programs, "");
}
