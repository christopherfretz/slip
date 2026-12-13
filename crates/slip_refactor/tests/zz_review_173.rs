//! Review probes for WP-434 (pattern friend keys). Each case relocates a
//! forward pattern friend whose namespace declaration only some observers
//! see, or whose chain only an instantiation declares, and has Clang
//! accept every image (`run` checks compiles and `slip verify`).

use super::*;

const H_CLASS: &str = "#pragma once\n\
    namespace legacy { template<class T> struct A { template<class U> friend struct B; private: int p = 3; }; }\n";
const B_CLASS: &str = "#pragma once\n#include \"h.h\"\n\
    namespace legacy { template<class U> struct B { int get() { return A<U>{}.p; } }; }\n";
const U0_CLASS: &str = "#include \"h.h\"\nint main() { $(legacy::A)<int> a; (void)a; return 0; }\n";
const U1_CLASS: &str = "#include \"b.h\"\nint main() { return $(legacy::B)<int>{}.get() != 3; }\n";

fn two() -> Vec<(&'static str, &'static [&'static str])> {
    vec![("u0.cpp", &[][..]), ("u1.cpp", &[][..])]
}

/// The namespace template is visible to u1 only: u0 sees the friend alone.
/// Staying either side must keep the grant and the befriended template together.
#[test]
fn zz_wp434_forward_class_friend_seen_by_one_observer() {
    let files = [("h.h", H_CLASS), ("b.h", B_CLASS), ("u0.cpp", U0_CLASS), ("u1.cpp", U1_CLASS)];
    for (tag, policy) in [("all", ""), ("stay_b", "stay legacy::B\n"), ("stay_a", "stay legacy::A\n")] {
        let r = run(&format!("zz_wp434_cls_{tag}"), &files, &two(), policy);
        assert_eq!(r.stays("legacy::A"), r.stays("legacy::B"), "{tag}: {}", r.summary());
    }
}

const H_FN: &str = "#pragma once\n\
    struct X {};\n\
    namespace legacy { template<class T> struct A { friend int peek(const X &); private: static const int p = 3; }; }\n";
const B_FN: &str = "#pragma once\n#include \"h.h\"\n\
    namespace legacy { inline int peek(const X &) { return A<int>::p; } }\n";
const U0_FN: &str = "#include \"h.h\"\nint main() { $(legacy::A)<int> a; (void)a; return 0; }\n";
const U1_FN: &str = "#include \"b.h\"\nint main() { return $(legacy::peek)(X{}) != 3; }\n";

/// The same with a friend function first declared in the pattern and defined
/// in a header only u1 includes.
#[test]
fn zz_wp434_forward_function_friend_seen_by_one_observer() {
    let files = [("h.h", H_FN), ("b.h", B_FN), ("u0.cpp", U0_FN), ("u1.cpp", U1_FN)];
    for (tag, policy) in [("all", ""), ("stay_peek", "stay legacy::peek\n"), ("stay_a", "stay legacy::A\n")] {
        let r = run(&format!("zz_wp434_fn_{tag}"), &files, &two(), policy);
        assert_eq!(r.stays("legacy::A"), r.stays("legacy::peek"), "{tag}: {}", r.summary());
    }
}

/// An instantiation-only chain (no written namespace declaration) next to a
/// later class template that befriends the same name after the instantiation.
#[test]
fn zz_wp434_instantiation_only_chain_relocates() {
    let src = "namespace legacy {\n\
               template<class T> struct A { template<class U> friend struct G; private: int p = 3; };\n\
               static_assert(sizeof(A<int>) > 0);\n\
               template<class T> struct C { template<class U> friend struct G; };\n\
               }\n\
               int main() { $(legacy::A)<int> a; $(legacy::C)<int> c; (void)a; (void)c; return 0; }\n";
    for (tag, policy) in [("all", ""), ("stay_c", "stay legacy::C\n")] {
        let _ = run(&format!("zz_wp434_inst_{tag}"), &[("a.cpp", src)], &one("a.cpp"), policy);
    }
}

/// Backward pattern friend of another class template: the befriended template
/// is declared before the granting pattern, so Kiln links the friend to it.
#[test]
fn zz_wp434_backward_class_friend_ties_the_grant() {
    let src = "namespace legacy {\n\
               template<class U> struct B;\n\
               template<class T> struct A { template<class U> friend struct B; private: int p = 3; };\n\
               template<class U> struct B { int get() { return A<U>{}.p; } };\n\
               }\n\
               int main() { $(legacy::A)<int> a; (void)a; return $(legacy::B)<int>{}.get() != 3; }\n";
    for (tag, policy) in [("stay_b", "stay legacy::B\n"), ("stay_a", "stay legacy::A\n")] {
        let r = run(&format!("zz_wp434_back_{tag}"), &[("a.cpp", src)], &one("a.cpp"), policy);
        assert_eq!(r.stays("legacy::A"), r.stays("legacy::B"), "{tag}: {}", r.summary());
    }
}
