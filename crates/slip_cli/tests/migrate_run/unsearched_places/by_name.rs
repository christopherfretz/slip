//! The condition on the name (`spec/migrate.md` §2.2, kind 7, item (8); WP-1006): a place
//! that the move touches leaves the lookup whole if no function of the looked-up name is in
//! it, before the move or after it.

use super::*;

/// The call `check(&legacy::Node::f)`, for which g++ searches `legacy` and `Node`, and the
/// front end does not. It takes the `check` that is outside, which converts its second
/// argument, so that another one can be better. `friend` is in `Node`, `other` before the call.
fn call(friend: &str, other: &str) -> String {
    format!(
        "template <class T> int check(void (T::*)(), long) {{ return 7; }}
namespace legacy {{ struct Node {{ {friend}void f() {{}} void f() const {{}} }}; }}
{other}
int main() {{ return check(&legacy::Node::f, 0); }}
"
    )
}

/// Better than the outer `check`.
const RIVAL: &str = "template <class T> int check(void (T::*)(), int) { return 50; }";

fn moves(tag: &str, main: &str) {
    published(&format!("named-{tag}"), &[("m.cpp", main)], &[]);
}

/// Refused. `returns`: what g++ 13 and clang++ give for the image all the same.
fn stops(tag: &str, main: &str, returns: [i32; 2]) {
    refused_image(&format!("named-{tag}"), main, &[], returns.map(Some));
}

#[test]
fn a_call_whose_places_have_no_function_of_the_name_moves() {
    moves("none", &call("", ""));
    let reduced = "namespace legacy { struct Node { void f() {} void f() const {} }; }
template<class T> void check(void (T::*)()) {}
int main() { check(&legacy::Node::f); return 7; }
";
    moves("reduced", reduced);
}

/// g++ finds the `check` of `legacy` before the move and after it, and cannot call it: the
/// image returns 7. The rule goes by the name alone.
#[test]
fn a_function_of_the_name_in_the_old_root_stops_the_run() {
    let old = "namespace legacy { inline int check(int) { return 50; } }";
    stops("old", &call("", old), [7, 7]);
}

/// The `check` of `acme` is better than the one outside. g++ searches `acme` only for the
/// image, which returns 50; clang++ never does.
#[test]
fn a_function_of_the_name_in_the_new_root_stops_the_run() {
    stops("new", &call("", &format!("namespace acme {{ {RIVAL} }}")), [50, 7]);
}

/// A friend goes with its class, so g++ finds the same before the move and after it: each
/// image returns 7. The second friend is no member of `legacy`: only the class has it.
#[test]
fn a_friend_of_the_name_stops_the_run() {
    let friend = "friend int check(Node, int) { return 50; } ";
    stops("friend", &call(friend, ""), [7, 7]);
    let global = call("friend int ::check(int, int); ", "int check(int, int) { return 50; }");
    stops("friend-global", &format!("int check(int, int);\n{global}"), [7, 7]);
}

/// A using-declaration of `legacy` is found before the move and after it (7), one of `acme`
/// for the image alone (50 with g++).
#[test]
fn a_using_declaration_of_a_function_of_the_name_stops_the_run() {
    let old = "namespace third { inline int check(int) { return 50; } }
namespace legacy { using third::check; }";
    stops("using-old", &call("", old), [7, 7]);
    let new = "namespace third { template <class T> int check(void (T::*)(), int) { return 50; } }
namespace acme { using third::check; }";
    stops("using-new", &call("", new), [50, 7]);
}

/// The same for an inline namespace of either root.
#[test]
fn a_function_of_the_name_in_an_inline_namespace_stops_the_run() {
    let old = "namespace legacy { inline namespace v1 { inline int check(int) { return 50; } } }";
    stops("inline-old", &call("", old), [7, 7]);
    let new = "namespace acme { inline namespace v1 {
template <class T> int check(void (T::*)(), int) { return 50; } } }";
    stops("inline-new", &call("", new), [50, 7]);
}

/// The lookup by arguments sees functions alone ([basic.lookup.argdep]/4), with g++ too.
#[test]
fn a_class_or_a_variable_of_the_name_moves() {
    for (tag, other) in [
        ("class", "namespace legacy { struct check { check(...) {} }; }"),
        ("variable", "namespace legacy { inline int check = 0; }"),
        ("new-class", "namespace acme { struct check { check(...) {} }; }"),
        (
            "using-class",
            "namespace third { struct check {}; } namespace legacy { using third::check; }",
        ),
    ] {
        moves(tag, &call("", other));
    }
}

/// The call is in a template, for two classes of `legacy`.
#[test]
fn a_call_in_a_template_moves() {
    let program = |other: &str| {
        format!(
            "template <class T> int check(void (T::*)(), long) {{ return 3; }}
namespace legacy {{ struct Node {{ void f() {{}} void f() const {{}} }};
struct Leaf {{ void f() {{}} void f(int) {{}} }}; }}
{other}
template <class N> int ask() {{ return check(&N::f, 0); }}
int main() {{ return 1 + ask<legacy::Node>() + ask<legacy::Leaf>(); }}
"
        )
    };
    moves("template", &program(""));
    let main = program(&format!("namespace acme {{ {RIVAL} }}"));
    stops("template-new", &main, [101, 7]);
}

/// The argument `X` brings the `touch` that the call takes, and `in`, which the front end
/// does not search, has none.
#[test]
fn a_call_of_a_mover_with_a_place_in_a_nested_namespace_moves() {
    let program = |nested: &str| {
        format!(
            "namespace legacy {{ struct X {{}};
template <class T> int touch(X, void (T::*)()) {{ return 7; }}
namespace in {{ struct Node {{ void f() {{}} void f() const {{}} }}; {nested} }} }}
int main() {{ return touch(legacy::X{{}}, &legacy::in::Node::f); }}
"
        )
    };
    moves("nested", &program(""));
    stops("nested-same", &program("inline int touch(int) { return 50; }"), [7, 7]);
}

/// An operator is a name like another. The `operator<<` of `acme` is better than the one
/// outside, and g++ finds it for the image (50).
#[test]
fn an_operator_of_a_touched_place_is_asked_by_name() {
    let program = |other: &str| {
        format!(
            "struct A {{}}; struct Any {{ Any(A) {{}} }};
template <class T> int operator<<(Any, void (T::*)()) {{ return 7; }}
namespace legacy {{ struct Node {{ void f() {{}} void f() const {{}} }}; }}
namespace acme {{ {other} }}
int main() {{ A a; return a << &legacy::Node::f; }}
"
        )
    };
    let function = |op: &str| {
        format!("template <class T> int operator{op}(A, void (T::*)()) {{ return 50; }}")
    };
    moves("operator", &program(&function(">>")));
    stops("operator-new", &program(&function("<<")), [50, 7]);
}

/// Since C++20 `a != b` is looked up as `==` too, and can be written for it: the name is
/// then that of any comparison.
#[test]
fn a_comparison_is_asked_by_every_name_it_can_have() {
    let program = |other: &str| {
        format!(
            "struct A {{}};
template <class T> bool operator!=(A, void (T::*)()) {{ return true; }}
namespace legacy {{ struct Node {{ void f() {{}} void f() const {{}} }}; {other} }}
int main() {{ A a; return a != &legacy::Node::f ? 7 : 50; }}
"
        )
    };
    moves("comparison", &program(""));
    let equal = program("inline bool operator==(Node, int) { return true; }");
    stops("comparison-equal", &equal, [7, 7]);
}

/// The place is a class that stays, of a namespace that stays: the move does not touch it,
/// though the other argument moves.
#[test]
fn a_class_that_stays_as_place_moves() {
    let main = "namespace legacy { struct X {}; }
namespace o { struct S { friend int touch(S, int) { return 50; } void m(int) {} template <class T> void m(T*) {} }; }
int touch(legacy::X, void (o::S::*)(int)) { return 7; }
int main() { return touch(legacy::X{}, &o::S::m); }
";
    moves("staying-class", main);
}

/// A command that the plan leaves out can declare a function that no other one shows, and
/// the place counts as before: the unit is refused, and is an item of the list (WP-1007).
#[test]
fn where_a_command_is_missing_a_touched_place_stops_the_run() {
    let main = call("", "");
    let low = ("low.S", "  .section .note.GNU-stack,\"\",@progbits\n");
    let case = Case::new("named-open", &[("m.cpp", &main), low]);
    each(|compiler, standard| {
        let left_out: &[&[&str]] = &[&[compiler.path.to_str().unwrap(), "-c", "low.S"]];
        let options = [ENGINE, "--publish-unconfirmed=LOW"];
        let (code, said, ran) = case.run_beside(compiler, standard, &options, "\"-c\"", left_out);
        assert_eq!(code, 1, "{}: {said}", ran.at);
        assert_eq!(get_str(&ran.summary, "stop_reason"), Some("conflicts"), "{}", ran.at);
        assert_eq!(get_u64(&ran.summary, "plan_gaps"), Some(1), "{}", ran.at);
        assert!(said.contains("lookup_unknown: ") && said.contains(NOT_WHOLE), "{said}");
        assert_eq!(ran.patch, "", "{}", ran.at);
    });
}
