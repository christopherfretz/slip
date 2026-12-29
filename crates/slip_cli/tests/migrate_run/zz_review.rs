//! Review probes for WP-952. Each asserts what should hold.
use super::*;

/// `int a, b` record in which order two templates start. The bound of `q`
/// changes that order once `legacy::E` is in `acme`: 7 before, 50 after.
const ORDER_DEP: &str = "#pragma once\n\
template <class T, class U> struct second { using type = U; };\n\
inline int n = 7;\n\
template <class T> struct S { static int v; };\n\
template <class T> int S<T>::v = (n = sizeof(T) == 4 ? 50 : 7);\n\
int hit(...);\n\
template <class T> struct K {\n\
  static constexpr int *p = &S<typename second<T, long>::type>::v;\n\
  char c[p ? 1 : 2];\n\
};\n\
namespace acme { int hit(const K<int> &); }\n\
struct B { };\n\
constexpr int pik(const B &) { return 1; }\n\
namespace acme { template <class T> constexpr int pik(const T &) { return 2; } }\n";

const ORDER: &str = "#include \"dep/dep.h\"\n\
namespace legacy { struct E { int v; }; }\n\
inline int q = sizeof(hit(legacy::E{}));\n\
int *a = &S<int>::v;\n\
int *b = &S<long>::v;\n\
int z = sizeof(K<int>);\n\
template <class T> int asks(T t) { BODY }\n\
namespace legacy { struct F : B { int v; }; }\n\
int other() { return asks(legacy::F{}); }\n\
int main() { return n; }\n";

/// The lines that accept every item of every list the run writes, then the
/// run with them must not publish: the compiled comparison refuses the reader
/// for the start-up order, which no line is about.
fn refused_however_the_lines_are_written(tag: &str, body: &str) {
    for compiler in gccs("a start-up order").into_iter().map(Rc::new) {
        let root = test_root(&format!("zz952-{tag}-{}", compiler.name));
        let mut program = differing(&root, "c++20");
        program.names = ["legacy", "acme"];
        program.files = vec![("dep/dep.h", ORDER_DEP.to_owned())];
        program.main = ORDER.replace("BODY", body);
        program.compiler = compiler;
        let lines = all("accept-change", &program.refused(""));
        let (code, out) = program.run(&lines);
        let lines = match code {
            1 => all("accept-change", &program.items()),
            _ => lines,
        };
        let (code, out) = if code == 1 { program.run(&lines) } else { (code, out) };
        if code == 0 {
            let values = program.values();
            panic!("published, the program returns {values:?} before and after:\n{out}");
        }
        program.nothing(&out);
    }
}

#[test]
fn zz_wp952_a_compiled_difference_is_not_accepted_beside_a_differing_row() {
    // The comparison says: the compiler emits something else.
    refused_however_the_lines_are_written("differs", "constexpr int v = pik(T{}); return v;");
}

#[test]
fn zz_wp952_a_comparison_that_cannot_compare_does_not_publish_unseen() {
    // The comparison says that it cannot compare: a ruling may instead let
    // this publish if the first line says that no outcome was compared.
    refused_however_the_lines_are_written("cannot", "return pik(t);");
}

/// The image does not compile with the compiler of the command: no line accepts it.
/// Passes at the head; fails if `not_compiled` of the judge is dropped.
#[test]
fn zz_wp952_an_image_that_does_not_compile_is_not_waived() {
    let dep = "#pragma once\n\
        struct X { explicit constexpr X() {} };\n\
        struct Y { };\n\
        struct B { };\n\
        constexpr int k(Y, const B &) { return 7; }\n\
        namespace legacy { }\n\
        namespace acme { constexpr int k(X, const B &) { return 9; } }\n\
        constexpr int pik(const B &) { return 1; }\n\
        namespace acme { template <class T> constexpr int pik(const T &) { return 2; } }\n";
    let main = "#include \"dep/dep.h\"\n\
        namespace legacy { struct E : B { int v; }; int g() { return 0; } }\n\
        template <class T> T &&dv();\n\
        template <class F, class A, class L, class = decltype(dv<F>()(dv<A>()))>\n\
        constexpr int can(L, int) { return 7; }\n\
        template <class F, class A, class L> constexpr int can(L, long) { return 50; }\n\
        constexpr auto t = [](auto x) -> decltype(k({}, x), char()) { return 0; };\n\
        int main() {\n\
          char a[([] { struct L { }; return can<decltype(t), legacy::E, L>(L{}, 0); }())];\n\
          static_assert(sizeof a == 7); return sizeof a + legacy::g();\n\
        }\n\
        template <class T> int asks(T t) { return pik(t); }\n\
        namespace legacy { struct F : B { int v; }; }\n\
        int other() { return asks(legacy::F{}); }\n";
    for compiler in gccs("a call that GCC resolves in another way").into_iter().map(Rc::new) {
        let root = test_root(&format!("zz952-compile-{}", compiler.name));
        let mut program = differing(&root, "c++17");
        program.names = ["legacy", "acme"];
        program.files = vec![("dep/dep.h", dep.to_owned())];
        program.main = main.to_owned();
        program.compiler = compiler;
        let first = all("accept-change", &program.refused(""));
        let both = all("accept-change", &program.refused(&first));
        program.fails(&both, "its compiler gives no answer for the image");
    }
}

/// A member function renamed by the command that the run prints is checked.
#[test]
fn zz_wp952_a_renamed_member_function_is_checked() {
    let root = test_root("zz952-member");
    let mut program = differing(&root, "c++17");
    program.files.clear();
    program.main = "namespace old { struct S { int k() { return 0; } }; }\n\
                    int main() { old::S s; return s.k(); }\n"
        .to_owned();
    program.published("rename old::S::m k\n");
}

/// The old name still names an owned entity: the run must not say it is renamed.
#[test]
fn zz_wp952_a_namespace_or_an_enumerator_that_is_still_there_is_not_checked() {
    for (tag, main, line) in [
        (
            "ns",
            "namespace old { namespace in { inline int z = 0; } inline int y = 0; }\n\
             int main() { return old::in::z + old::y; }\n",
            "rename old::in y\n",
        ),
        (
            "enumerator",
            "namespace old { enum E { A }; inline int y = 0; }\n\
             int main() { return old::A + old::y; }\n",
            "rename old::A y\n",
        ),
    ] {
        let root = test_root(&format!("zz952-{tag}"));
        let mut program = differing(&root, "c++17");
        program.files.clear();
        program.main = main.to_owned();
        program.fails(line, "is not applied");
    }
}
