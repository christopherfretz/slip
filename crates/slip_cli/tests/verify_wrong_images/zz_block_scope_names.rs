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

/// A member using-declaration of a local class writes nothing because its
/// shadows are said to be units. In a lambda they are not: the class is in the
/// lambda's stream alone, and what the declaration brings in is in no byte.
#[test]
fn zz_a_member_using_declaration_in_a_lambda_that_names_another_base_is_rejected() {
    let program = |at: &str, named: &str, place: &str, compares: bool| {
        let base = |equal: &str| {
            format!("struct B {{ bool operator==(const B&) const {{ return {equal}; }} }};")
        };
        let body = if compares {
            "struct M { L l; bool operator==(const M&) const = default; }; M m{}; return m == m ? 7 : 50;"
        } else {
            "return 7;"
        };
        let lambda = format!(
            "[] {{ struct L : llvm::{at}::B, llvm::w::msys::B {{ using {named}::B::operator==; }}; {body} }}"
        );
        format!(
            "namespace llvm {{ namespace {at} {{ {} }} namespace w {{ namespace msys {{ {} }}\n{} }} }}\n\
             int main() {{ return llvm::w::g(); }}\n",
            base("true"),
            base("false"),
            place.replace('#', &lambda)
        )
    };
    let mut wrong = Vec::new();
    for (tag, place) in [
        ("function", "inline int g() { return #(); }"),
        ("member", "struct S { int m() { return #(); } }; inline int g() { return S{}.m(); }"),
        ("variable", "inline int v = #(); inline int g() { return v; }"),
        ("alias", "using A = decltype(#); inline int g() { return A{}(); }"),
    ] {
        for compares in [true, false] {
            let pre = program("sys", "sys", place, compares);
            let right = program("msys", "llvm::msys", place, compares);
            let image_ = program("msys", "msys", place, compares);
            let tag = format!("zz-member-{tag}-{compares}");
            let after = if compares { 50 } else { 7 };
            assert_eq!([&pre, &right, &image_].map(|t| value(&tag, t)), [7, 7, after], "{tag}");
            accepted(&tag, MOVES, &pre, &right);
            let (result, _) = image(&tag, MOVES, &pre, &image_);
            if result.accepted() {
                wrong.push(tag);
            }
        }
    }
    assert!(wrong.is_empty(), "wrong images accepted: {wrong:?}");
}

/// What a dependent qualifier holds beyond its entity is not written a second
/// time with the nominee. It has no record there, and would make a right image
/// indeterminate and take the finding of a wrong one.
#[test]
fn zz_an_alias_in_a_dependent_qualifier_leaves_the_nominee_determinate() {
    let program = |at: &str, named: &str, bound: &str| {
        let members = "template<class T> struct Y { }; template<class T> using Z = Y<T>; \
            template<class T, int> struct V { static constexpr int m = 1; };";
        format!(
            "namespace llvm {{ namespace {at} {{ {members} }}\nnamespace w {{ namespace msys {{ {members} }}\n\
             template<class T> void g(int n) {{ {bound} using {named}::V<T, sizeof({named}::Z<int>)>::m; }}\n}} }}\n"
        )
    };
    accepted("zz-dep-alias", MOVES, &program("sys", "sys", ""), &program("msys", "llvm::msys", ""));
    let bound = "int a[n];";
    let (result, _) = image(
        "zz-dep-alias-bound",
        MOVES,
        &program("sys", "sys", bound),
        &program("msys", "msys", bound),
    );
    assert!(result.findings.iter().any(|(k, _)| k == "changed"), "{result:?}");
}
