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

fn audited_openings(tag: &str, files: &[(&str, &str)], source: &str, movers: u64) {
    let root = test_root(&format!("wp501-{tag}"));
    let summary = run_with_options(&root, "10", source, "", files, &["--site-ladders"]);
    assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"));
    wp495_census::check(&summary, movers, 0, 100.0, &[]);
    let ladder = wp463_ladders::report(&summary);
    assert!(rows(ladder, "moved_without_span").is_empty(), "{ladder:?}");
    let id = Digest::from_hex(get_str(&summary, "overlay").unwrap()).unwrap();
    let store = Store::open(&root.join("store"), Access::Shared).unwrap();
    let image =
        Overlay::from_bytes(&store.read_object(Object::Overlay, &id).unwrap().unwrap()).unwrap();
    // Each header has one opening. Check the applied interval and the
    // complete published bytes, including every separate redeclaration.
    let mut tus = vec!["m.cpp"];
    for &(name, text) in files {
        let path = root.join("src").join(name);
        let index = image.find(path.as_os_str().as_bytes()).unwrap();
        let file = &image.files[index];
        let bytes = store.read_blob(&file.post.content).unwrap().unwrap();
        if name == "Statistic.cpp" {
            tus.push(name);
            // Both the qualified friend and its definition need their own write.
            let declarator = "legacy::PrintStatisticsJSON";
            let sites: Vec<_> = text.match_indices(declarator).collect();
            assert_eq!(sites.len(), 2);
            for (at, _) in sites {
                let lo = at as u64;
                assert!(
                    file.spans
                        .iter()
                        .any(|s| (s.pre_lo, s.pre_hi) == (lo, lo + declarator.len() as u64))
                );
            }
            let expected =
                text.replace("legacy", "acme").replacen("(raw_ostream", "(::acme::raw_ostream", 1);
            assert_eq!(bytes, expected.as_bytes());
            continue;
        }
        let [span] = file.spans.as_slice() else { panic!("{name}: {:?}", file.spans) };
        let lo = text.find("legacy").unwrap() as u64;
        assert_eq!((span.pre_lo, span.pre_hi), (lo, lo + 6));
        assert_eq!((span.post_lo, span.post_hi), (lo, lo + 4));
        assert_eq!(bytes, text.replacen("legacy", "acme", 1).as_bytes());
    }
    let patch = fs::read_to_string(root.join("final.patch")).unwrap();
    assert!(patch.contains("+void acme::"), "{patch}");
    wp343_compile_image(tag, &root.join("src"), &root.join("vfs.json"), &tus, &patch);
}

#[test]
fn wp501_friend_operators_and_named_functions_in_one_header() {
    let headers = [(
        "DynamicAPInt.h",
        "#pragma once
namespace legacy {
struct DynamicAPInt {
    long value;
    friend bool operator==(long, const DynamicAPInt&);
    friend bool operator==(const DynamicAPInt&, long);
    friend DynamicAPInt& operator+=(DynamicAPInt&, long);
    friend DynamicAPInt abs(DynamicAPInt);
    friend DynamicAPInt gcd(DynamicAPInt, DynamicAPInt);
    void m();
};
inline bool operator==(long n, const DynamicAPInt& a) { return a.value == n; }
inline bool operator==(const DynamicAPInt& a, long n) { return n == a.value; }
inline DynamicAPInt& operator+=(DynamicAPInt& a, long n) { a.value += n; return a; }
inline DynamicAPInt abs(DynamicAPInt a) { return a; }
DynamicAPInt gcd(DynamicAPInt, DynamicAPInt);
}
",
    )];
    let source = r#"#include "DynamicAPInt.h"
void legacy::DynamicAPInt::m() {}
int main() { legacy::DynamicAPInt a{}; a.m(); a += 2L; return 2L == a && abs(a) == 2L ? 0 : 1; }
"#;
    audited_openings("friend-operators-and-named-functions-in-one-header", &headers, source, 6);
}

#[test]
fn wp501_friend_classes_first_declared_without_definitions() {
    let headers = [(
        "BalancedPartitioning.h",
        "#pragma once
namespace legacy {
struct BalancedPartitioning {
    friend class X;
    friend class Y;
    friend class Z;
    friend class W;
    void m();
};
}
",
    )];
    let source = r#"#include "BalancedPartitioning.h"
void legacy::BalancedPartitioning::m() {}
int main() { legacy::BalancedPartitioning a{}; a.m(); return 0; }
"#;
    audited_openings("friend-classes-first-declared-without-definitions", &headers, source, 5);
}

#[test]
fn wp501_friend_class_defined_later_in_the_same_header() {
    let headers = [(
        "SmallPtrSet.h",
        "#pragma once
namespace legacy {
struct SmallPtrSet { friend class X; void m(); };
class X {};
}
",
    )];
    let source = r#"#include "SmallPtrSet.h"
void legacy::SmallPtrSet::m() {}
int main() { legacy::SmallPtrSet a{}; a.m(); return 0; }
"#;
    audited_openings("friend-class-defined-later-in-the-same-header", &headers, source, 2);
}

#[test]
fn wp501_friend_class_declared_forwarded_and_defined_in_three_headers() {
    let headers = [
        (
            "APFloat.h",
            "#pragma once
namespace legacy { class APSInt; }
",
        ),
        (
            "APInt.h",
            "#pragma once
namespace legacy {
struct APInt { friend class APSInt; void m(); };
}
",
        ),
        (
            "APSInt.h",
            r#"#pragma once
#include "APInt.h"
namespace legacy { class APSInt {}; }
"#,
        ),
    ];
    let source = r#"#include "APInt.h"
#include "APFloat.h"
#include "APSInt.h"
void legacy::APInt::m() {}
int main() { legacy::APInt a{}; a.m(); return 0; }
"#;
    audited_openings(
        "friend-class-declared-forwarded-and-defined-in-three-headers",
        &headers,
        source,
        2,
    );
}

#[test]
fn wp501_friend_with_a_qualified_redeclaration_and_definition_in_another_reader() {
    // Timer.h introduces the function in the reader defining Timer::start.
    // Statistic.cpp sees the ordinary declaration first. Its qualified friend
    // and definition cannot settle the outside observation in the first reader.
    let files = [
        (
            "Statistic.h",
            "#pragma once
namespace legacy {
struct raw_ostream {};
void PrintStatisticsJSON(raw_ostream &OS);
}
",
        ),
        (
            "Timer.h",
            "#pragma once

namespace legacy {
struct raw_ostream;
class Timer {
    friend void PrintStatisticsJSON(raw_ostream &OS);
public:
    void start();
};
}
",
        ),
        (
            "Statistic.cpp",
            r#"#include "Statistic.h"
#include "Timer.h"
using namespace legacy;
class Statistics {
    friend void legacy::PrintStatisticsJSON(raw_ostream &OS);
};
void legacy::PrintStatisticsJSON(raw_ostream &OS) {}
"#,
        ),
    ];
    let source = r#"#include "Timer.h"
#include "Statistic.h"
void legacy::Timer::start() {}
int main() { legacy::raw_ostream os; legacy::PrintStatisticsJSON(os); }
"#;
    audited_openings("friend-qualified-in-another-reader", &files, source, 3);
}
