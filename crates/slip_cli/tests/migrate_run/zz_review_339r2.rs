//! Round 2 review probes for the ladder write audit: friends tied to a
//! written class opening beside a qualified member definition in another
//! file. Each shape publishes; the census must count no stayer and the
//! audit must list no mover without a write.
use super::wp438_judge::run_with_options;
use super::wp463_ladders::rows;
use super::*;

fn shape(tag: &str, header: &str, src: &str, expect_in_patch: &str) {
    let root = test_root(&format!("zz339r2-{tag}"));
    let s = run_with_options(&root, "10", src, "", &[("s.h", header)], &["--site-ladders"]);
    if let Ok(dir) = std::env::var("ZZ_DUMP") {
        fs::write(Path::new(&dir).join(format!("{tag}.json")), json::write_pretty(&s).unwrap())
            .unwrap();
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let census = get_field(&s, "stayer_census").unwrap();
    let ladders = get_field(&rows(&s, "rounds")[0], "site_ladders").unwrap();
    eprintln!(
        "{tag}: movers {:?} stayers {:?} unexplained {:?} moved_without_span {:?}",
        get_u64(census, "movers"),
        get_u64(census, "stayers"),
        get_u64(census, "unexplained"),
        rows(ladders, "moved_without_span")
    );
    assert!(patch.contains(expect_in_patch), "{tag}: {patch}");
    assert_eq!(get_u64(census, "stayers"), Some(0), "{tag}: {census:?}");
    assert!(
        rows(ladders, "moved_without_span").is_empty(),
        "{tag}: {:?}",
        rows(ladders, "moved_without_span")
    );
}

#[test]
fn zz339r2_befriended_function_defined_qualified_beside_a_member_definition() {
    shape(
        "befriended-qualified",
        "#pragma once\nnamespace legacy { struct A { friend int f(A); void m(); }; int f(A); }\n",
        "#include \"s.h\"\nint legacy::f(legacy::A) { return 2; }\nvoid legacy::A::m() {}\nint main() { legacy::A a; a.m(); return f(a) - 2; }\n",
        "+int acme::f(",
    );
}

#[test]
fn zz339r2_hidden_friend_of_a_class_template_beside_a_member_definition() {
    shape(
        "template-friend",
        "#pragma once\nnamespace legacy { template <class T> struct A { friend int hidden(A) { return 2; } void m(); }; }\n",
        "#include \"s.h\"\ntemplate <class T> void legacy::A<T>::m() {}\nint main() { legacy::A<int> a; a.m(); return hidden(a) - 2; }\n",
        "+namespace acme {",
    );
}

#[test]
fn zz339r2_hidden_friend_of_a_nested_class_beside_a_member_definition() {
    shape(
        "nested-friend",
        "#pragma once\nnamespace legacy { struct A { struct In { int n; friend bool operator==(In a, In b) { return a.n == b.n; } }; void m(); }; }\n",
        "#include \"s.h\"\nvoid legacy::A::m() {}\nint main() { legacy::A a; a.m(); legacy::A::In x{1}, y{1}; return x == y ? 0 : 1; }\n",
        "+namespace acme {",
    );
}

#[test]
fn zz339r2_hidden_friend_beside_a_nested_member_definition() {
    shape(
        "nested-member",
        "#pragma once\nnamespace legacy { struct A { struct In { int n; friend bool operator==(In a, In b) { return a.n == b.n; } void k(); }; }; }\n",
        "#include \"s.h\"\nvoid legacy::A::In::k() {}\nint main() { legacy::A::In x{1}, y{1}; x.k(); return x == y ? 0 : 1; }\n",
        "+namespace acme {",
    );
}
