//! The ladder audit must find a write for every friend moved with its
//! class, including when a member definition appears in another file.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::rows;
use super::*;

fn shape(tag: &str, header: &str, src: &str, expect_in_patch: &str) {
    let root = test_root(&format!("wp501-{tag}"));
    let s = run_with_options(&root, "10", src, "", &[("s.h", header)], &["--site-ladders"]);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    let census = get_field(&s, "stayer_census").unwrap();
    let ladders = get_field(&rows(&s, "rounds")[0], "site_ladders").unwrap();
    assert_eq!(get_str(&s, "stop_reason"), Some("refusal_free"));
    assert!(patch.contains(expect_in_patch), "{tag}: {patch}");
    assert_eq!(get_u64(census, "stayers"), Some(0), "{tag}: {census:?}");
    assert!(
        rows(ladders, "moved_without_span").is_empty(),
        "{tag}: {:?}",
        rows(ladders, "moved_without_span")
    );
}

#[test]
fn wp501_befriended_function_defined_qualified_beside_a_member_definition() {
    shape(
        "befriended-qualified",
        "#pragma once\nnamespace legacy { struct A { friend int f(A); void m(); }; int f(A); }\n",
        "#include \"s.h\"\nint legacy::f(legacy::A) { return 2; }\nvoid legacy::A::m() {}\nint main() { legacy::A a; a.m(); return f(a) - 2; }\n",
        "+int acme::f(",
    );
}

#[test]
fn wp501_hidden_friend_of_a_class_template_beside_a_member_definition() {
    shape(
        "template-friend",
        "#pragma once\nnamespace legacy { template <class T> struct A { friend int hidden(A) { return 2; } void m(); }; }\n",
        "#include \"s.h\"\ntemplate <class T> void legacy::A<T>::m() {}\nint main() { legacy::A<int> a; a.m(); return hidden(a) - 2; }\n",
        "+namespace acme {",
    );
}

#[test]
fn wp501_hidden_friend_of_a_nested_class_beside_a_member_definition() {
    shape(
        "nested-friend",
        "#pragma once\nnamespace legacy { struct A { struct In { int n; friend bool operator==(In a, In b) { return a.n == b.n; } }; void m(); }; }\n",
        "#include \"s.h\"\nvoid legacy::A::m() {}\nint main() { legacy::A a; a.m(); legacy::A::In x{1}, y{1}; return x == y ? 0 : 1; }\n",
        "+namespace acme {",
    );
}

#[test]
fn wp501_hidden_friend_beside_a_nested_member_definition() {
    shape(
        "nested-member",
        "#pragma once\nnamespace legacy { struct A { struct In { int n; friend bool operator==(In a, In b) { return a.n == b.n; } void k(); }; }; }\n",
        "#include \"s.h\"\nvoid legacy::A::In::k() {}\nint main() { legacy::A::In x{1}, y{1}; x.k(); return x == y ? 0 : 1; }\n",
        "+namespace acme {",
    );
}

#[test]
fn wp501_friend_operator_defined_inline_at_namespace_scope_in_its_header() {
    // The declaration in the class and the namespace definition can be
    // written by one opening or by two separate openings in the header.
    for (tag, reopen, overloaded) in [
        ("inline", "", false),
        ("reopened", "} namespace legacy {", false),
        ("overloaded", "", true),
    ] {
        let (declaration, definition) = if overloaded {
            (
                "friend bool operator==(const DynamicAPInt&, long);",
                "inline bool operator==(const DynamicAPInt& a, long n) { return a.value == n; }",
            )
        } else {
            ("", "")
        };
        let header = format!(
            "#pragma once
namespace legacy {{
struct DynamicAPInt {{
    long value;
    friend bool operator==(long, const DynamicAPInt&);
    {declaration}
    void m();
}};
{reopen}
{definition}
inline bool operator==(long n, const DynamicAPInt& a) {{ return n == a.value; }}
}}
"
        );
        let root = test_root(&format!("wp501-friend-{tag}"));
        let src = "#include \"s.h\"
void legacy::DynamicAPInt::m() {}
int main() { legacy::DynamicAPInt a{3}; a.m(); return 3L == a ? 0 : 1; }
";
        let s = run_with_options(&root, "10", src, "", &[("s.h", &header)], &["--site-ladders"]);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap();
        let census = s.get("stayer_census").unwrap();
        assert_eq!(get_str(&s, "stop_reason"), Some("refusal_free"));
        assert_eq!(
            get_u64(census, "movers"),
            Some(2 + u64::from(overloaded)),
            "{tag}: {census:?} {patch}"
        );
        assert_eq!(get_u64(census, "stayers"), Some(0));
        let sweep = rows(&s, "rounds")[0].get("site_ladders").unwrap();
        assert!(rows(sweep, "moved_without_span").is_empty(), "{tag}: {sweep:?} {patch}");
        assert!(patch.contains("+void acme::DynamicAPInt::m()"), "{patch}");
        assert_eq!(
            patch.matches("+namespace acme {").count()
                + patch.matches("+} namespace acme {").count(),
            if reopen.is_empty() { 1 } else { 2 },
            "{patch}"
        );
        wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &["m.cpp"], &patch);
    }
}
