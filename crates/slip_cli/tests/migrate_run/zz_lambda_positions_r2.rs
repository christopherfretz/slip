//! Probes: positions the list of `spec/landed/migrate/WP-569.md`, "Kiln names
//! the namespace", leaves out, and a friend that stops the run with no lambda.
use super::*;

/// A member of an explicitly specialized class, defined outside it. The member
/// is no specialization itself (`struct Q<$>::I`, no `template <>`). The name
/// alone pins the class and all else moves; in a lambda the run ends without an
/// image. Passes today, as the `wp569_namespace_owned_lambda_in_*` tests do.
#[test]
fn zz_namespace_owned_lambda_in_the_name_of_a_specialized_class_member() {
    for (tag, member) in [
        ("member-class", "struct Q<$>::I { int v; };"),
        ("member-enum", "enum class Q<$>::E : int { e };"),
        ("member-union", "union Q<$>::U { int v; };"),
    ] {
        owner_is_the_namespace(
            tag,
            &format!(
                "namespace legacy {{ template <int N> struct Q {{}};\n\
                 template <> struct Q<4> {{ struct I; enum class E : int; union U; }}; }}\n\
                 // apart\n// apart\nnamespace legacy {{ {member} }}"
            ),
        );
    }
}

/// The section says the name alone pins the declaration in every position but an
/// unnamed enumeration's underlying type and an alias's attribute. In the head of
/// an anonymous union, or an attribute of an unnamed enumeration, it pins nothing
/// either: the file stays as it is. Passes today.
#[test]
fn zz_a_name_in_the_head_of_an_unnamed_declaration_pins_nothing() {
    for (tag, declaration) in [
        ("union", "static union alignas($) { int au; };"),
        ("enumeration", "enum __attribute__((aligned($))) { ue };"),
    ] {
        let body = format!("namespace legacy {{ {declaration} }}");
        let plain = beside_unrelated(&format!("zz-{tag}-plain"), &body, "DEPK()");
        let other = "namespace acme { int elsewhere() { return 0; } }".to_owned();
        assert_eq!(plain, ("refusal_free".to_owned(), Some(1), vec![other]), "{tag}");
        let lambda = beside_unrelated(&format!("zz-{tag}-lambda"), &body, LAMBDA);
        assert_eq!(lambda, ("verify_rejected".to_owned(), Some(1), vec![]), "{tag}");
    }
}

/// Found on the way, no lambda: a class held by a refused name, with a friend
/// type of a class outside the old namespace. The run stops with `unit_unknown:
/// owned stay-set unit … is not in any members fact`. Fails today.
#[test]
fn zz_a_held_class_with_a_friend_outside_the_old_namespace() {
    for (tag, friend) in [("class", "friend Gl;"), ("specialization", "friend struct Arg<4>;")] {
        let body = format!(
            "struct Gl {{}};\ntemplate <int N> struct Arg {{}};\n\
             namespace legacy {{ struct F {{ {friend} int a = $; }}; }}"
        );
        assert_eq!(
            beside_unrelated(&format!("zz-friend-{tag}"), &body, "DEPK()"),
            only_the_holder_stays()
        );
    }
}
