//! Wrong images whose block-scope declaration no longer names what it named,
//! and which verify accepts. Each test asserts the wanted result.

use super::block_scope_names::{accepted, image, value};

const MOVES: &str = "relocate llvm::sys => llvm :: msys\n";

/// `operator==` of a defaulted comparison is found through `declaration`, or
/// else the template in `fb` is picked and the program returns 50.
fn defaulted(head: &str, at: &str, declaration: &str) -> String {
    format!(
        "{head}struct E {{ int v; }};\n\
         namespace fb {{ template<class T> bool operator==(const T&, const T&) {{ return false; }} }}\n\
         namespace llvm {{ namespace {at} {{ inline bool operator==(E, E) {{ return true; }} }} }}\n\
         int g() {{ using namespace fb; {declaration}\n\
         struct L {{ E e; bool operator==(const L&) const = default; }}; return L{{}} == L{{}} ? 7 : 50; }}\n\
         int main() {{ return g(); }}\n"
    )
}

fn not_accepted(tag: &str, pre: &str, post: &str) {
    let (result, _) = image(tag, MOVES, pre, post);
    assert!(!result.accepted(), "{tag}: a wrong image is accepted: {result:?}");
    assert_eq!(result.tier, (0, 0), "{tag}: {result:?}");
    assert!(result.findings.iter().any(|(k, _)| k == "changed"), "{tag}: {result:?}");
}

/// The digest writes the namespace and not the kind of the declaration, so a
/// directive and an alias of one namespace are equal.
#[test]
fn zz_a_directive_that_becomes_an_alias_is_rejected() {
    let pre = defaulted("", "sys", "using namespace llvm::sys;");
    let post = defaulted("", "msys", "namespace A = llvm::msys;");
    assert_eq!([&pre, &post].map(|t| value("zz-kind", t)), [7, 50]);
    not_accepted("zz-kind", &pre, &post);
}

/// Everything moves, no member is kept, and an empty `sys` is left. The
/// directive still names it.
#[test]
fn zz_a_directive_left_at_the_emptied_old_namespace_is_rejected() {
    let old = "namespace llvm { namespace sys { } }\n";
    let pre = defaulted("", "sys", "using namespace llvm::sys;");
    let wrong = defaulted(old, "msys", "using namespace llvm::sys;");
    let right = defaulted(old, "msys", "using namespace llvm::msys;");
    assert_eq!([&pre, &wrong, &right].map(|t| value("zz-left", t)), [7, 50, 7]);
    accepted("zz-left-right", MOVES, &pre, &right);
    not_accepted("zz-left", &pre, &wrong);
}

/// A dependent using-declaration has no shadow, so nothing says what it names:
/// in a pattern, a generic lambda, a branch every instantiation discards and
/// a local class.
#[test]
fn zz_a_dependent_using_declaration_that_names_another_template_is_rejected() {
    let members = "template<class U> struct X { enum class E { a }; }; template<class U> struct B { void m(); };";
    let mut verified = Vec::new();
    for (tag, function) in [
        ("pattern", "template<class T> void g() { using #::X<T>::E::a; }"),
        ("generic", "template<class T> void g() { [](auto) { using #::X<T>::E::a; }; }"),
        (
            "discarded",
            "template<class T> void g() { if constexpr (sizeof(T) == 1) { using #::X<T>::E::a; } } template void g<int>();",
        ),
        (
            "local-class",
            "template<class T> void g() { struct L : llvm::@::B<T>, llvm::w::msys::B<T> { using #::B<T>::m; }; }",
        ),
    ] {
        let program = |at: &str, named: &str| {
            format!(
                "namespace llvm {{ namespace {at} {{ {members} }} namespace w {{ namespace msys {{ {members} }}\n{}\n}} }}\n",
                function.replace('@', at).replace('#', named)
            )
        };
        let tag = format!("zz-dependent-{tag}");
        let pre = program("sys", "sys");
        accepted(&format!("{tag}-right"), MOVES, &pre, &program("msys", "llvm::msys"));
        let (result, _) = image(&tag, MOVES, &pre, &program("msys", "msys"));
        if result.accepted() {
            verified.push(tag);
        }
    }
    assert!(verified.is_empty(), "wrong images accepted: {verified:?}");
}
