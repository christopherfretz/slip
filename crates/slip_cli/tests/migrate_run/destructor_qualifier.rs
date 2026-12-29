//! The qualifier of a destructor call in a template (`docs/wp/WP-923.md`,
//! `spec/landed/digest-kinds/WP-923.md`): the front end keeps what `p->T::~T()` names, in the
//! template and in each instance, so `slip verify` compares it. Which forms it still does not
//! keep, and that no image passes in which such a qualifier names another type.

use std::collections::BTreeSet;

use super::emitted_images::{Compiler, Ran, clang, gccs};
use super::equal_undecided::{Case, ENGINE, NOT_CLOSED, decided_in, left_open, moved, value};
use super::wp463_ladders::rows;
use super::wp567_member_qualifier::verify_whole_image;
use super::wp630_flipped_value::{findings_of, image_report};
use super::*;

const LOST: &str = "unaccounted spelling/pseudo-destructor-qualifier";
/// The closed world, with the declared set that [`verify_whole_image`] reads.
const CLOSED: [&str; 4] = [ENGINE, "--closed-world", "--declared", "ROOT/declared.decl"];

fn compilers() -> Vec<Compiler> {
    let mut all = gccs("destructor calls with a qualifier");
    all.push(clang());
    all
}

/// The causes of the undecided rows that `slip verify` has for the image, each once.
fn causes(ran: &Ran) -> (String, BTreeSet<String>) {
    let report = verify_whole_image(&ran.root, "store");
    let groups = get_field(&report, "findings").and_then(|found| get_field(found, "groups"));
    let groups = groups.and_then(Value::as_array).unwrap();
    let causes = groups.iter().map(|g| {
        assert_eq!(get_str(g, "pre"), get_str(g, "post"), "{}: {g:?}", ran.at);
        get_str(g, "cause").unwrap().to_owned()
    });
    (get_str(&report, "verdict").unwrap().to_owned(), causes.collect())
}

/// The image is published and right, and the records alone decide it: the comparison of the
/// emitted code had no undecided row, and `slip verify` has no finding.
fn decided_by_records(case: &Case, compiler: &Compiler, standard: &str, code: i32) {
    let ran = case.run(compiler, standard, &CLOSED);
    moved(&ran, compiler, standard, [code, code]);
    let readers = rows(&ran.summary, "emitted");
    assert!(!readers.is_empty(), "{}", ran.at);
    for reader in readers {
        let undecided = get_field(reader, "undecided");
        assert!(matches!(undecided, None | Some(Value::Null)), "{}: {reader:?}", ran.at);
    }
    assert_eq!(causes(&ran), ("verified".to_owned(), BTreeSet::new()), "{}", ran.at);
}

/// The front end keeps no qualifier. The row stays undecided: the comparison of the emitted
/// code decides the reader in the closed world, and without it nothing is published.
fn undecided(case: &Case, compiler: &Compiler, code: i32, moves: &str) {
    let standard = "c++17";
    let ran = case.run(compiler, standard, &CLOSED);
    moved(&ran, compiler, standard, [code, code]);
    decided_in(&ran, "/m.cpp");
    let expected = ("not_verified".to_owned(), BTreeSet::from([LOST.to_owned()]));
    assert_eq!(causes(&ran), expected, "{}", ran.at);

    let ran = case.run(compiler, standard, &[ENGINE]);
    left_open(&ran, NOT_CLOSED);
    let stay = format!("{LOST}; {NOT_CLOSED}: all that m.cpp reads: {moves}");
    assert_eq!(wp636_stays::causes(&ran.root, &ran.summary), [stay], "{}", ran.at);
}

/// `this->Rep<T, D>::~Rep()`, as a reference count of a library destroys itself.
const REP: &str = "#pragma once
namespace acme { namespace vend {
template <class T, class D> struct Rep { virtual ~Rep() {} void release(); };
template <class T, class D> void Rep<T, D>::release() { this->Rep<T, D>::~Rep(); }
} }
";
const RELEASES: &str = "#include \"dep/lib.h\"
namespace legacy { struct W { int x; };
int use(W w) { acme::vend::Rep<W, int>* r = nullptr; if (r) r->release(); return w.x; } }
int main() { return legacy::use(legacy::W{1}); }
";
/// `ref().T::~T()`, as an optional value of a library destroys what it holds.
const OPT: &str = "#pragma once
namespace vend { template <class T> struct Opt {
alignas(T) unsigned char buf[sizeof(T)];
T& ref() { return *reinterpret_cast<T*>(buf); }
void destroy_impl() { ref().T::~T(); } }; }
";
const DESTROYS: &str = "#include \"dep/lib.h\"
namespace legacy { struct W { int x; };
int use(W w) { vend::Opt<W> o; o.destroy_impl(); return w.x; } }
int main() { return legacy::use(legacy::W{1}); }
";

/// The two forms that libraries write.
#[test]
fn a_destructor_with_a_dependent_qualifier_is_decided_by_records() {
    for (tag, dep, main) in [("rep", REP, RELEASES), ("opt", OPT, DESTROYS)] {
        let case = Case::new(&format!("dtor-{tag}"), &[("dep/lib.h", dep), ("m.cpp", main)]);
        for compiler in &compilers() {
            for standard in ["c++17", "c++23"] {
                decided_by_records(&case, compiler, standard, 1);
            }
        }
    }
}

/// A read-only class template `H` with `member`, which `call` instantiates. The destructor
/// of `V` counts in `n`.
fn limit(tag: &str, before: &str, member: &str, call: &str) -> Case {
    let dep = format!(
        "#pragma once
namespace vend {{ inline int n = 0;
struct V {{ int x = 1; ~V() {{ ++n; }} }};
inline V& make() {{ return *new V; }}
{before}
template <class T> struct H {{ {member} }}; }}
"
    );
    let main = format!(
        "#include \"dep/lib.h\"
namespace legacy {{ struct W {{ int x; }}; int use(W w) {{ {call} return vend::n + w.x; }} }}
int main() {{ return legacy::use(legacy::W{{1}}); }}
"
    );
    Case::new(&format!("dtor-limit-{tag}"), &[("dep/lib.h", &dep), ("m.cpp", &main)])
}

const GO: &str = "vend::H<vend::V>::go();";
const GO_ON: &str = "vend::H<vend::V>::go(vend::make());";

/// The object does not depend on `T`. The front end kept `T` here before too, and none of these
/// programs had an undecided row. The instance has the template's own node, whose qualifier is
/// `T`; which type that is, the arguments of the instance say, and they are a part of its key
/// ([`no_image_with_another_qualifier_is_accepted`]).
#[test]
fn a_dependent_qualifier_on_an_object_of_a_known_class_is_decided() {
    for (tag, before, member, call) in [
        ("reference", "inline V& v = make();", "static void go() { v.T::~V(); }", GO),
        ("object", "extern V v; inline V v;", "static void go() { v.T::~V(); }", GO),
        ("member", "", "V& m = make(); void go() { m.T::~V(); }", "vend::H<vend::V>().go();"),
        ("static", "", "static inline V& s = make(); static void go() { s.T::~V(); }", GO),
        ("call", "", "static void go() { make().T::~V(); }", GO),
        ("parameter", "", "static void go(V& v) { v.T::~V(); }", GO_ON),
        ("local", "", "static void go() { V& v = make(); v.T::~V(); }", GO),
    ] {
        let case = limit(tag, before, member, call);
        for compiler in &compilers() {
            decided_by_records(&case, compiler, "c++17", 2);
        }
    }
}

/// The name before the last is no type name alone: `expr_nns` of the template has all of it.
#[test]
fn a_prefixed_qualifier_is_decided() {
    let trait_ = "template <class T> struct TT { typedef T type; };";
    let typed = "struct U { typedef V type; };";
    for (tag, before, member, call) in [
        (
            "type",
            typed,
            "static void go(V& v) { v.T::type::~V(); }",
            "vend::H<vend::U>::go(vend::make());",
        ),
        ("injected", "", "static void go(V& v) { v.T::V::~V(); }", GO_ON),
        ("trait", trait_, "static void go(V& v) { v.TT<T>::type::~V(); }", GO_ON),
    ] {
        let case = limit(tag, before, member, call);
        for compiler in &compilers() {
            decided_by_records(&case, compiler, "c++17", 2);
        }
    }
}

const X: &str = "template <class T> struct X { ~X() { ++n; } };";

/// An alias of a class template before the name, on an object of that class.
#[test]
fn an_alias_as_qualifier_is_decided() {
    let alias = format!("{X} template <class T> using A = X<T>;");
    let call = "static vend::X<int> x; vend::H<int>::go(&x);";
    for (tag, before, member) in [
        ("alias", &*alias, "static void go(X<T>* p) { p->A<T>::~X(); }"),
        ("local-alias", X, "static void go(X<T>* p) { using U = X<T>; p->U::~X(); }"),
    ] {
        let case = limit(tag, before, member, call);
        for compiler in &compilers() {
            decided_by_records(&case, compiler, "c++17", 2);
        }
    }
}

/// A closure in a class template: in the instance of the class, the call is still in a template
/// and its qualifier is the replacement of `T`.
#[test]
fn a_replaced_parameter_as_qualifier_is_decided() {
    let member = "static void go(V& v) { [](auto* p) { p->T::~T(); }(&v); }";
    let case = limit("replaced", "", member, GO_ON);
    for compiler in &compilers() {
        decided_by_records(&case, compiler, "c++17", 2);
    }
}

/// KNOWN LIMITS, right images. No record has the qualifier of `i.T::~T()` for an `int`, nor
/// of `p->N::Y<T>::~Y()`, which Clang does not accept.
#[test]
fn a_qualifier_without_a_record_stays_undecided() {
    let _back_out = back_out::back_out();
    let int = limit(
        "int",
        "",
        "static void go(int& i) { i.T::~T(); }",
        "int i = 0; vend::H<int>::go(i); ++vend::n;",
    );
    for compiler in &compilers() {
        undecided(&int, compiler, 2, "legacy::W; legacy::use(legacy::W)");
    }
    let dep = "#pragma once
inline int n = 0;
namespace N { template <class T> struct Y { ~Y() { ++n; } }; }
namespace vend { template <class T> void destroy(N::Y<T>* p) { p->N::Y<T>::~Y(); } }
";
    let main = "#include \"dep/lib.h\"
namespace legacy { struct W { int x; };
int use(W w) { static N::Y<int> y; vend::destroy(&y); return n + w.x; } }
int main() { return legacy::use(legacy::W{1}); }
";
    let named = Case::new("dtor-limit-prefixed", &[("dep/lib.h", dep), ("m.cpp", main)]);
    for compiler in &gccs("a namespace before the qualifier") {
        undecided(&named, compiler, 2, "legacy::W; legacy::use(legacy::W)");
    }
}

/// Two classes `W` are the bases of `D`. Every name but `n1` and `n2` means the first one
/// outside of `acme` and the second one in it.
const TWO: &str = "#pragma once
inline int n = 0;
namespace n1 { struct W { int a = 0; ~W() { n += 6; } }; }
namespace n2 { struct W { int b = 0; ~W() { n += 50; } }; }
struct D : n1::W, n2::W { };
inline D& make() { return *new D; }
inline D& r = make();
struct S { D& m = make(); static inline D& s = make(); };
struct Tag1 { using type = n1::W; };
struct Tag2 { using type = n2::W; };
using Q = n1::W;
using Tag = Tag1;
template <class T> using A = n1::W;
template <class T> struct Tr { using type = n1::W; };
namespace acme {
using Q = n2::W;
using Tag = Tag2;
template <class T> using A = n2::W;
template <class T> struct Tr { using type = n2::W; };
}
";
/// The destination has a `W` where the use names the moved one.
const STAYER: &str = "#pragma once
inline int n = 0;
namespace acme { namespace sub { struct W { int b = 0; ~W() { n += 50; } }; } }
";

/// `slip verify` refuses the image that a person would write, for what the qualifier names:
/// each program returns 7, and its image 51.
#[test]
fn no_image_with_another_qualifier_is_accepted() {
    let mut programs = Vec::new();
    // `T` is a default argument, or the argument that the use writes.
    for (object, value) in
        [("reference", "r"), ("member", "S().m"), ("static", "S::s"), ("call", "make()")]
    {
        for (form, name, argument) in [
            ("param", "T::~T", "Q"),
            ("type", "T::type::~W", "Tag"),
            ("trait", "Tr<T>::type::~W", "int"),
            ("alias", "A<T>::~W", "int"),
        ] {
            let body = format!("void f() {{ {value}.{name}(); }}");
            programs.push((
                format!("{form}-{object}"),
                TWO,
                format!("template <class T = {argument}> {body}"),
                "f<>()",
            ));
            if form == "param" || form == "type" {
                programs.push((
                    format!("{form}-{object}-written"),
                    TWO,
                    format!("template <class T> {body} inline void g() {{ f<{argument}>(); }}"),
                    "g()",
                ));
            }
        }
    }
    for (form, body, call) in [
        ("dependent", "template <class P, class T = Q> void f(P* p) { p->T::~T(); }", "f(&r)"),
        ("name", "template <class P> void f(P* p) { p->Q::~Q(); }", "f(&r)"),
        ("local", "template <class P> void f(P* p) { using U = Q; p->U::~U(); }", "f(&r)"),
        (
            "local-trait",
            "template <class P> void f(P* p) { using U = typename Tr<P>::type; p->U::~U(); }",
            "f(&r)",
        ),
        ("closure", "template <class T = Q> void f() { [](auto& w) { w.T::~T(); }(r); }", "f<>()"),
        (
            "class",
            "template <class T = Q> struct H { static void f() { r.T::~T(); } };",
            "H<>::f()",
        ),
    ] {
        programs.push((form.to_owned(), TWO, body.to_owned(), call));
    }
    let stayer = "struct W { int a = 0; ~W() { n += 6; } };
struct D : W, ::acme::sub::W { };
inline D& extern_w = *new D;
template <class T> struct H { static void go() { extern_w.T::~T(); } };
namespace sub { inline void g() { H<W>::go(); } }";
    programs.push(("stayer".to_owned(), STAYER, stayer.to_owned(), "sub::g()"));

    for (tag, dep, body, call) in &programs {
        let main = format!(
            "#include \"dep/dep.h\"\nnamespace legacy {{ {body} }}\n\
             int main() {{ legacy::{call}; return n + 1; }}\n"
        );
        let image =
            main.replace("namespace legacy", "namespace acme").replace("legacy::", "acme::");
        let tag = format!("dtor-{tag}");
        let (report, _) = image_report(&[], &tag, "c++17", [&main, &image], dep);
        let root = test_root(&format!("{tag}-values"));
        for (dir, text, wanted) in [("src", &main, 7), ("image", &image, 51)] {
            let tree = root.join(dir);
            fs::create_dir_all(tree.join("dep")).unwrap();
            fs::write(tree.join("dep/dep.h"), dep).unwrap();
            fs::write(tree.join("m.cpp"), text).unwrap();
            for compiler in &compilers() {
                assert_eq!(value(compiler, "c++17", &tree, "-O0"), wanted, "{tag}: {dir}");
            }
        }
        assert_eq!(get_str(&report, "verdict"), Some("not_verified"), "{tag}");
        // Not only an undecided row, which another comparison could accept.
        let found = findings_of(&report);
        let changed = |f: &String| f.starts_with("changed ") || f.starts_with("derived_changed ");
        assert!(found.iter().any(changed), "{tag}: {found:?}");
    }
}

/// A template that nothing calls, and `$` is the destructor call in its signature.
const SIGNATURES: [(&str, &str); 4] = [
    ("return", "template <class T, class U> auto f(T* p, U*) -> decltype($, 1);"),
    ("default", "template <class T, class U, class = decltype($)> int f(T* p, U*);"),
    (
        "partial",
        "template <class T, class U, class = void> struct S;
template <class T, class U> struct S<T, U, decltype($)> { };",
    ),
    ("alias", "template <class T, class U> using Al = decltype($);"),
];
const SIGNATURE_NAMES: &str = "#pragma once
struct V { int a = 0; ~V() { } };
template <class T> struct Tr { using type = V; };
template <class T> using A = V;
template <class T> T&& dv();
";

/// A hand edit that names another template parameter in a signature. Nothing calls the
/// template, so both programs return the same: only the records can tell. No migration
/// proposes such an edit.
#[test]
fn no_signature_with_another_qualifier_is_accepted() {
    for (shape, signature) in SIGNATURES {
        for (tag, before, after) in [
            ("param", "dv<T&>().T::~T()", "dv<T&>().U::~T()"),
            ("unqualified", "dv<T&>().~T()", "dv<T&>().U::~T()"),
            ("class", "dv<T&>().T::~V()", "dv<T&>().U::~V()"),
            ("type", "dv<V&>().T::type::~type()", "dv<V&>().U::type::~type()"),
            ("trait", "dv<V&>().Tr<T>::type::~type()", "dv<V&>().Tr<U>::type::~type()"),
            (
                "alias-argument",
                "dv<T&>().A<typename T::X>::~V()",
                "dv<T&>().A<typename U::X>::~V()",
            ),
        ] {
            let program = |space: &str, call: &str| {
                format!(
                    "#include \"dep/dep.h\"\nnamespace {space} {{ inline int k() {{ return 1; }}\n\
                     {} }}\nint main() {{ return {space}::k(); }}\n",
                    signature.replace('$', call)
                )
            };
            let texts = [program("legacy", before), program("acme", after)];
            let tag = format!("dtor-signature-{shape}-{tag}");
            let (report, _) =
                image_report(&[], &tag, "c++17", [&texts[0], &texts[1]], SIGNATURE_NAMES);
            assert_eq!(get_str(&report, "verdict"), Some("not_verified"), "{tag}");
            let found = findings_of(&report);
            assert!(found.iter().any(|f| f.starts_with("changed ")), "{tag}: {found:?}");
        }
    }
}

/// The same signatures where the migration only writes the new namespace: in none, in the object
/// and in the qualifier. (A namespace in the qualifier of a dependent object stops the planner,
/// `the qualifier chain forks`, as before.)
#[test]
fn a_signature_with_a_requalified_destructor_name_is_decided_by_records() {
    let dep = "#pragma once\ntemplate <class T> T&& dv();\n";
    for (shape, signature) in SIGNATURES {
        let calls = [
            ("param", "dv<T&>().T::~T()"),
            ("object", "(dv<legacy::Tr<T>&>(), dv<T&>()).T::~T()"),
            ("name", "dv<legacy::W&>().legacy::W::~W()"),
        ];
        for (tag, call) in calls {
            let main = format!(
                "#include \"dep/lib.h\"
namespace legacy {{ struct W {{ int x; }}; template <class T> struct Tr {{ using type = T; }}; }}
namespace user {{ {} }}
int main() {{ return legacy::W{{1}}.x; }}
",
                signature.replace('$', call)
            );
            let tag = format!("dtor-requalified-{shape}-{tag}");
            let case = Case::new(&tag, &[("dep/lib.h", dep), ("m.cpp", &main)]);
            for compiler in &compilers() {
                decided_by_records(&case, compiler, "c++17", 1);
            }
        }
    }
}

/// Which overload is chosen depends on `typename T::X`, an argument that `A` does not use.
/// `f` returns 6 where the substitution fails and 50 where it does not.
fn overloads(space: &str, call: &str) -> String {
    format!(
        "#include \"dep/dep.h\"
struct Has {{ using X = int; }};
namespace {space} {{
template <class T, class U> auto f(T* p, U*, int) -> decltype({call}, 1) {{ return 50; }}
template <class T, class U> int f(T*, U*, ...) {{ return 6; }}
inline int k() {{ return f((V*)nullptr, (Has*)nullptr, 1) + 1; }} }}
int main() {{ return {space}::k(); }}
"
    )
}

/// The program returns 7 and its hand image 51 (Clang; g++ 13 and 14 crash on the image).
#[test]
fn an_unused_alias_argument_of_a_qualifier_is_compared() {
    let texts = [
        overloads("legacy", "p->A<typename T::X>::~V()"),
        overloads("acme", "p->A<typename U::X>::~V()"),
    ];
    let (report, values) =
        image_report(&[], "dtor-alias-overload", "c++17", [&texts[0], &texts[1]], SIGNATURE_NAMES);
    assert_eq!(values, [51]);
    assert_eq!(get_str(&report, "verdict"), Some("not_verified"));
    let found = findings_of(&report);
    assert!(found.iter().any(|f| f.starts_with("changed ")), "{found:?}");
}

/// KNOWN WRONG, as before WP-923. On an object of a known class neither `T` nor `U` is left in
/// the type that the qualifier names, so the call is a member access of `V` and the argument
/// of the alias is in no row. The hand images return 51, the program 7.
#[test]
fn known_wrong_wp923_an_unused_alias_argument_on_a_known_object_is_not_compared() {
    let before = overloads("legacy", "V().A<typename T::X>::~V()");
    for (tag, call) in [("other", "V().A<typename U::X>::~V()"), ("none", "V().~V()")] {
        let after = overloads("acme", call);
        let tag = format!("dtor-alias-known-{tag}");
        let (report, values) = image_report(&[], &tag, "c++17", [&before, &after], SIGNATURE_NAMES);
        assert_eq!(values, [51], "{tag}");
        assert_eq!(get_str(&report, "verdict"), Some("verified"), "{tag}");
    }
}
