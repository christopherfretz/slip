//! WP-958, spec/landed/migrate/WP-958.md §1. A populated destination.
use super::super::emitted_images::gccs;
use super::*;

/// Require both digest acceptance and a published, working image.
fn equal(tag: &str, main: &str, call: &str) {
    let ended = equal_without_a_compiler(tag, &program(tag, main));
    assert_eq!(ended.table("accepted", "equal"), 1, "{}", ended.out);
    assert!(ended.ran.patch.contains(call), "{}", ended.ran.patch);
}

/// The records refuse these images before a compiler can release them.
fn conflict(tag: &str, main: &str, kind: &str, digest: &str) -> Ended {
    let ended = without_a_compiler(tag, &program(tag, main), &FIRST);
    assert_eq!((ended.code, ended.ran.patch.as_str()), (1, ""), "{}", ended.out);
    assert_eq!(get_str(&ended.ran.summary, "stop_reason"), Some("conflicts"));
    assert_eq!(ended.count("decided_by_digest"), Some(0));
    assert_eq!(ended.table("refused", digest), 1, "{}", ended.out);
    let items = rows(ended.conflicts.as_ref().unwrap(), "items");
    assert!(items.iter().any(|item| get_str(item, "kind") == Some(kind)), "{items:?}");
    ended
}

#[test]
fn wp958_umbrella() {
    equal(
        "umbrella",
        "namespace acme {
struct Ref { int v; };
template <class T> int isa(const T &) { return 1; }
inline int h(int) { return 2; }
}
namespace legacy {
using acme::Ref;
using acme::isa;
using acme::h;
inline int h(long) { return 3; }
inline int g(Ref r) { return r.v + isa(r) + h(0) + h(0L); }
}
int main() { return legacy::g(legacy::Ref{0}) - 6; }\n",
        "acme::g(acme::Ref{0})",
    );
}

#[test]
fn wp958_nested() {
    equal(
        "nested",
        "namespace acme { namespace detail { int a() { return 2; } } }
namespace legacy { namespace detail { int b() { return 3; } } }
int main() { return acme::detail::a() + legacy::detail::b() - 5; }\n",
        "acme::detail::b()",
    );
}

#[test]
fn wp958_same_signature() {
    let ended = conflict(
        "same",
        "namespace acme { int g() { return 2; } }
namespace legacy { int g() { return 3; } }
int main() { return acme::g() + legacy::g() - 5; }\n",
        "sema_redefinition",
        "unknown",
    );
    assert_eq!(ended.reasons(), ["image: UnitHasErrors"]);
}

#[test]
fn wp958_using_clash() {
    let ended = conflict(
        "clash",
        "namespace o { struct R { int v; }; }
namespace acme { struct R { int w; }; }
namespace legacy { using o::R; inline int g(R r) { return r.v; } }
int main() { return legacy::g(legacy::R{0}); }\n",
        "sema_using_decl_conflict",
        "unknown",
    );
    assert_eq!(ended.reasons(), ["image: UnitHasErrors"]);
}

/// Both namespaces hold the same using-declaration, and the image has it twice in one,
/// which C++ allows. The records miss the one that moved and refuse the reader. Its digest
/// is equal, so it overrules them (WP-979).
#[test]
fn wp958_using_redundant() {
    let main = "namespace o { struct R { int v; }; }
namespace acme { using o::R; }
namespace legacy { using o::R; inline int g(R r) { return r.v; } }
int main() { return legacy::g(legacy::R{0}); }\n";
    let case = program("redundant", main);
    for option in [FIRST, ONLY] {
        let ended = without_a_compiler("redundant", &case, &option);
        ended.published();
        for gcc in gccs("wp958_using_redundant") {
            moved(&ended.ran, &gcc, STANDARD, [0, 0]);
        }
        let both = "+namespace acme { using o::R; inline int g(R r)";
        assert!(ended.ran.patch.contains(both), "{}", ended.ran.patch);
        assert_eq!(ended.table("refused", "equal"), 1, "{}", ended.out);
        let decided = ["decided_by_digest", "decided_by_digest_over_records"];
        assert_eq!(decided.map(|key| ended.count(key)), [Some(0), Some(1)], "{}", ended.out);
        assert!(ended.reasons().is_empty());
    }
    // Without a digest nothing speaks against the records.
    let ended = without_a_compiler("redundant", &case, &["--outcome-digest", "off"]);
    assert_eq!((ended.code, ended.ran.patch.as_str()), (1, ""), "{}", ended.out);
    let items = rows(ended.conflicts.as_ref().unwrap(), "items");
    assert!(items.iter().any(|item| get_str(item, "kind") == Some("Removed")), "{items:?}");
}

/// Both WP-953 unknown cases now have a key for the unnamed member.
#[test]
fn wp958_unnamed_member_is_equal() {
    let with_assert = format!("static_assert([] {{ return 4; }}() == 4);\n{UNNAMED_MEMBER}");
    for (tag, main) in [("union", UNNAMED_MEMBER), ("union-assert", with_assert.as_str())] {
        let case = program(tag, main);
        for option in [FIRST, ONLY] {
            let ended = without_a_compiler(tag, &case, &option);
            ended.published();
            assert_eq!(ended.count("decided_by_digest"), Some(1), "{}", ended.out);
        }
    }
}
