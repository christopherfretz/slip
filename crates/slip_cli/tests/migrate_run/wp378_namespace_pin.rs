//! A macro that opens the namespace itself and explicitly instantiates a static data
//! member (LLVM's `LLVM_INSTANTIATE_REGISTRY` shape), end to end (WP-378,
//! `spec/landed/migrate/WP-378.md`; WP-389). An explicit instantiation of a variable
//! declares nothing (`spec/ast.md` §18.3): since Kiln WP-5011 (WP-383) the names it
//! writes are held by the directive's written declaration, not by the namespace.
use super::*;

use wp276_reader_veto::{published_compiled, published_under, refused_under};

/// The read-only header that defines `GRT` (`dep/grt.h`).
const GRT: &str = "#pragma once\n#define GRT GR\n";

/// The macro's opening and the template it instantiates move together, and its
/// argument is written from the root: `C::node` is the argument `GR` with its tail in
/// the body (WP-387, H1 (a): the tail never decides).
#[test]
fn wp378_instantiation_in_a_macro_moves_with_its_argument() {
    let own = "#pragma once\nnamespace legacy {\n\
        template<class T> struct R { static T* h; typedef T type; typedef T node; };\n\
        struct G {};\nusing GR = R<G>;\n}\n\
        #define INST(C) namespace legacy { \\\n\
        template<class T> T* R<T>::h = nullptr; \\\n\
        template C::node* R<C::type>::h; }\n";
    let a = "#include \"own.h\"\nusing namespace legacy;\nINST(GR)\n\
        int user() { return R<G>::h ? 1 : 0; }\n";
    let files = [("own.h", own), ("a.cpp", a)];
    let patch = published_under("wp378-inst", &files, &["a.cpp"], "").patch;
    for line in ["+INST(::acme::GR)\n", "+#define INST(C) namespace acme { \\\n"] {
        assert!(patch.contains(line), "{line}\n{patch}");
    }
}

/// `legacy::GR` is kept and `R` moves, so the opening that instantiates `R` moves too:
/// in `acme` the argument `GR` finds nothing. `GRT` is a read-only header's macro, so
/// no edit can write it from the root (an owned macro's body is tier-2 text since
/// WP-373).
#[test]
fn wp389_instantiation_whose_read_only_argument_stays_is_refused() {
    let own = "#pragma once\nnamespace legacy {\ntemplate<class T> struct R { static int h; };\n\
        template<class T> int R<T>::h = 0;\nstruct G {};\nusing GR = G;\n}\n";
    let a = "#include \"own.h\"\n#include \"dep/grt.h\"\n\
        namespace legacy { template int R<GRT>::h; }\n\
        int user() { return legacy::R<legacy::G>::h; }\n";
    let files = [("dep/grt.h", GRT), ("own.h", own), ("a.cpp", a)];
    let causes = refused_under("wp378-holder", &files, &["a.cpp"], "stay legacy::GR\n");
    assert_eq!(causes, ["sema_undeclared_var_use dep/grt.h:2"]);
}

/// LLVM's `LLVM_INSTANTIATE_REGISTRY`: a macro opens the namespace and
/// explicitly instantiates a class template's static members, one of them a
/// member function whose parameter type is written `RC::node` (`RC` the macro's
/// argument).
pub(super) const WP378_REGISTRY: &str = "#pragma once\nnamespace legacy {\n\
    template<class T> class Registry { public: typedef T type; class node { public: node* Next; };\n\
    static node* Head; static void add_node(node* N); };\n\
    struct GCS {};\ntypedef Registry<GCS> GCRegistry;\n}\n\
    #define INSTREG(RC) \\\n  namespace legacy { \\\n\
    template<typename T> typename Registry<T>::node *Registry<T>::Head = nullptr; \\\n\
    template<typename T> void Registry<T>::add_node(typename Registry<T>::node *N) { Head = N; } \\\n\
    template RC::node *Registry<RC::type>::Head; \\\n\
    template void Registry<RC::type>::add_node(RC::node*); \\\n  }\n";

/// The user of [`WP378_REGISTRY`]'s macro.
pub(super) const WP378_REGISTRY_USER: &str = "#include \"own.h\"\nusing namespace legacy;\n\
    INSTREG(GCRegistry)\nint user() { return Registry<GCS>::Head ? 1 : 0; }\n";

/// The typedef is kept by policy (lib/IR's `llvm::GCRegistry`): it is written for the
/// moved `Registry`, and the instantiations, whose parameter is written `RC::node`,
/// move with the template.
#[test]
fn wp378_registry_of_a_staying_typedef_moves() {
    let files = [("own.h", WP378_REGISTRY), ("a.cpp", WP378_REGISTRY_USER)];
    let policy = "stay legacy::GCRegistry\n";
    let patch = published_under("wp378-registry-stay", &files, &["a.cpp"], policy).patch;
    for line in [
        "+using namespace legacy; using namespace ::acme;\n",
        "+} namespace legacy { typedef ::acme::Registry<::acme::GCS> GCRegistry; } namespace acme {\n",
        "+  namespace acme { \\\n",
    ] {
        assert!(patch.contains(line), "{line}\n{patch}");
    }
}

/// WP-378's §11.9 order shape (RQ-11): `legacy::in::GR` is kept and `legacy::GR`
/// moves, so the argument `GR` of the moved instantiation would find `acme::GR` and
/// instantiate `R<long>` instead. The image compiles; the records of `R` differ.
#[test]
fn wp389_read_only_argument_that_would_name_another_type_is_refused() {
    let own = "#pragma once\nnamespace legacy { using GR = long; namespace in {\n\
        template<class T> struct R { static int h; };\n\
        template<class T> int R<T>::h = 0;\nstruct G {};\nusing GR = G;\n} }\n";
    let a = "#include \"own.h\"\n#include \"dep/grt.h\"\n\
        namespace legacy { namespace in { template int R<GRT>::h; } }\n\
        int user() { return legacy::in::R<legacy::in::G>::h + legacy::GR(0); }\n";
    let files = [("dep/grt.h", GRT), ("own.h", own), ("a.cpp", a)];
    let causes = refused_under("wp378-byname", &files, &["a.cpp"], "stay legacy::in::GR\n");
    let derived = "DerivedChanged own.h:3";
    assert_eq!(
        causes,
        ["Added own.h:3", "Changed own.h:3", derived, derived, "digest_different own.h:3"]
    );
}

/// WP-389's rule reaches every instance with no text
/// (`spec/landed/migrate/WP-389.md`): the members of `R<int>`, its nested
/// class's static member and the hidden friend `g(R<int>)` take `R`'s stayer
/// side, so in the mover `m` the ADL call `g(r)` (class A) and the member call
/// `r.f()` (class L) propose `spell_s` (`relocate_requalify`'s
/// `wp389_every_textless_instance_takes_its_patterns_side`). Neither has a
/// site: the apply leaves both calls as written, and Clang and `slip verify` accept
/// the image.
#[test]
fn wp389_every_textless_instance_maps_and_verifies() {
    let a = "namespace legacy {\n\
        template<class T> struct R { static int h; int f(); struct I { static int k; }; \
        enum E { e0 }; friend int g(R) { return 2; } };\n\
        template<class T> int R<T>::h = 0;\n\
        template<class T> int R<T>::f() { return h; }\n\
        template<class T> int R<T>::I::k = 0;\n\
        int m() { R<int> r; return g(r) + R<int>::h + r.f() + R<int>::I::k + R<int>::e0; }\n\
        }\n\
        template struct legacy::R<char>;\n\
        int u() { return legacy::R<long>::h + legacy::m(); }\n";
    let files = [("a.cpp", a)];
    let patch = published_compiled("wp389-reach", &files, &["a.cpp"], "stay legacy::R\n").patch;
    for line in [
        "+int m() { ::legacy::R<int> r; return g(r) + ::legacy::R<int>::h + r.f() + \
         ::legacy::R<int>::I::k + ::legacy::R<int>::e0; }\n",
        "+int u() { return legacy::R<long>::h + acme::m(); }\n",
        " template struct legacy::R<char>;\n",
    ] {
        assert!(patch.contains(line), "{line}\n{patch}");
    }
}
