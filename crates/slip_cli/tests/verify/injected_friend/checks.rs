//! Checks that hold in both images, of which Kiln keeps no account in some
//! positions: what the destination adds is used by the check, and asks for
//! the class on the way.

use super::{CONCEPTS, Program, SAME, WRONG, program, refused};

const HEAD: &str = "struct Tag { friend constexpr int flag(Tag); };\n\
    template <class T> struct Inj { friend constexpr int flag(Tag) { return 1; } };\n\
    struct B { };\nconstexpr int hit(const B&) { return 1; }\n";

/// (name, declaration, use, the type the check asks of). `REQ` is the check.
const HOSTS: [(&str, &str, &str, &str); 7] = [
    (
        "auto",
        "int h(auto t) requires (REQ) { return 0; }",
        "int x = h(legacy::E{});",
        "decltype(t)",
    ),
    (
        "member",
        "template <class T> struct S { int h(auto) requires (REQ) { return 0; } };",
        "int x = S<legacy::E>().h(1);",
        "T",
    ),
    (
        "guide",
        "template <class T> struct G { template <class U> G(U) { } };\n\
         template <class T> G(T, int) -> G<int>;\n\
         template <class T> requires (REQ) G(T) -> G<int>;",
        "using X = decltype(G(legacy::E{}));",
        "T",
    ),
    (
        "comparison",
        "template <class T> struct Q {\n\
         int v; bool operator<=>(const Q&) const requires (REQ) = default;\n};",
        "bool x = Q<legacy::E>{} == Q<legacy::E>{};",
        "T",
    ),
    (
        "lambda",
        "template <class T> int w(T t) { return [](T) requires (REQ) { return 0; }(t); }",
        "int x = w(legacy::E{});",
        "T",
    ),
    (
        "lambda-deduced",
        "template <class T> auto w(T t) { return [](T) requires (REQ) { return 0; }(t); }",
        "int x = w(legacy::E{});",
        "T",
    ),
    (
        "lambda-variable",
        "template <class T> struct V {\n\
         static constexpr auto l = [](T) requires (REQ) { return 0; };\n};",
        "constexpr int x = V<legacy::E>::l(legacy::E{});",
        "T",
    ),
];

/// How the check uses the name.
const USES: [(&str, &str); 5] = [
    ("call", "requires { hit(TT{}); }"),
    ("size", "sizeof(hit(TT{})) == sizeof(int)"),
    ("value", "hit(TT{}) == 1"),
    ("noexcept", "noexcept(hit(TT{})) || true"),
    ("nested", "requires { requires sizeof(hit(TT{})) == 4; }"),
];

/// What the destination adds: a function that asks for the class in a
/// parameter, a body, a return type to deduce or a default template
/// argument, and one that never does.
const CONVERSION: (&str, &str) = ("conversion", "constexpr int hit(const Inj<int>&) { return 1; }");
const ADDED: [(&str, &str); 5] = [
    CONVERSION,
    ("body", "template <class T> constexpr int hit(const T&) { return sizeof(Inj<T>) > 0; }"),
    (
        "deduced",
        "template <class T> constexpr auto hit(const T&) { return int(sizeof(Inj<T>) > 0); }",
    ),
    (
        "argument",
        "template <class T, int = sizeof(Inj<T>)> constexpr int hit(const T&) { return 1; }",
    ),
    ("unrelated", "template <class T> constexpr int hit(const T&) { return 1; }"),
];

pub(super) fn programs() -> Vec<Program> {
    let mut all = Vec::new();
    for (host, declaration, used, asked) in HOSTS {
        // The four that are no lambdas have an account of their check, and
        // the destination function that the check rejects is the one added.
        let lambda = host.starts_with("lambda");
        for (use_name, check) in USES {
            for (added, candidate) in if lambda { &ADDED[..] } else { &ADDED[..1] } {
                let check = check.replace("TT", asked);
                let own = matches!(*added, "conversion" | "unrelated");
                // Read before the class is asked for by the program itself.
                let reader = super::INIT
                    .replace("Inj<int>", if own { "Inj<int>" } else { "Inj<legacy::E>" });
                let (clang, gcc) = match (host, use_name, *added) {
                    ("lambda", ..) | (_, _, "unrelated") => (SAME, SAME),
                    (_, "call" | "noexcept", "body") if lambda => (SAME, SAME),
                    (_, "size" | "nested", "body") if lambda => (SAME, WRONG),
                    _ => (WRONG, WRONG),
                };
                all.push(program(
                    &format!("{host}-{use_name}-{added}"),
                    &format!(
                        "{HEAD}{}\nnamespace legacy {{ }}\nnamespace acme {{ {candidate} }}\n",
                        declaration.replace("REQ", &check)
                    ),
                    (
                        &format!(
                            "namespace legacy {{ struct E : B {{ int v; }}; }}\n{used}\n{reader}"
                        ),
                        None,
                    ),
                    CONCEPTS,
                    clang,
                    gcc,
                ));
            }
        }
    }
    all
}

#[test]
fn a_check_that_holds_and_asks_for_the_class() {
    let all = programs();
    let right = all.iter().filter(|p| p.right()).count();
    assert_eq!((all.len(), right), (95, 39));
    refused("friend-checks", &all);
}
