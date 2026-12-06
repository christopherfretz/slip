//! The selected destructor and the type name used to call it are
//! distinct bindings. Kiln WP-4668 records both.

use super::{Fixture, assert_verdict, groups, oracle, run_bounded, states, wp261_run};

fn clang_accepts(name: &str, images: &[&str]) {
    let proof = Fixture::scratch(name);
    for (index, source) in images.iter().enumerate() {
        let path = proof.join(format!("{index}.cpp"));
        std::fs::write(&path, source).unwrap();
        let mut clang = oracle::oracle().compile();
        clang.env("TMPDIR", proof.path()).args(["-std=c++17", "-fsyntax-only"]).arg(path);
        let out = run_bounded(clang);
        assert_eq!(out.code(), Some(0), "{name} image {index}: {out:?}");
    }
}

const RULE: &str = "relocate legacy => :: mason";
const TUS: &[(&str, &str)] = &[("main.cpp", "")];

#[test]
fn wp325_written_destructor_forms_verify_after_relocation() {
    let pre = "\
namespace legacy {
struct Impl { ~Impl() {} };
template<class T> struct Wrap { ~Wrap() {} };
using Count = int;
template<class T> struct E {
  using error_type = Impl;
  void release(Impl *i, Wrap<int> *w, T *p, int *n) {
    i->~error_type();
    w->~Wrap<int>();
    p->~T();
    n->~Count();
  }
};
void injected(Wrap<int> *w) { w->~Wrap(); }
void release(E<Impl> *e, Impl *i, Wrap<int> *w, int *n) { e->release(i, w, i, n); }
}
";
    let post = pre.replace("namespace legacy", "namespace mason");
    clang_accepts("wp325-forms-clang", &[pre, &post]);
    let (out, report) = wp261_run("wp325-forms", &[("main.cpp", pre, &post)], TUS, RULE, None);
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
    assert!(groups(&report).is_empty(), "{out:?}");
}

#[test]
fn wp325_another_alias_of_the_same_destroyed_type_is_a_difference() {
    let pre = "\
namespace legacy {
struct Impl { ~Impl() {} };
using First = Impl;
using Second = Impl;
template<class T> void release(Impl *p) { p->~First(); }
}
";
    let moved = pre.replace("namespace legacy", "namespace mason");
    let wrong = moved.replace("p->~First()", "p->~Second()");
    clang_accepts("wp325-alias-clang", &[pre, &moved, &wrong]);
    let (out, report) = wp261_run("wp325-alias", &[("main.cpp", pre, &moved)], TUS, RULE, None);
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
    assert!(groups(&report).is_empty(), "{out:?}");

    let (out, report) =
        wp261_run("wp325-rebound-alias", &[("main.cpp", pre, &wrong)], TUS, RULE, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
    let findings = groups(&report);
    assert_eq!(
        findings.iter().map(|(kind, name)| (kind.as_str(), name.as_str())).collect::<Vec<_>>(),
        [("derived_changed", "template <class> void legacy::release(legacy::Impl *)::<operands>")],
        "{out:?}"
    );
}

/// The base call on a derived receiver still has no written type at
/// the WP-4668 pin. The changed selected destructor is an independent finding.
#[test]
fn wp325_another_selected_destructor_is_a_difference() {
    let pre = "\
namespace legacy {
struct Base { ~Base() {} };
struct Derived : Base { ~Derived() {} };
template<class T> void release(Derived *p) { p->Base::~Base(); }
}
";
    let moved = pre.replace("namespace legacy", "namespace mason");
    let wrong = moved.replace("p->Base::~Base()", "p->Derived::~Derived()");
    clang_accepts("wp325-selected-clang", &[pre, &moved, &wrong]);

    let operands = "template <class> void legacy::release(legacy::Derived *)::<operands>";
    let (out, report) =
        wp261_run("wp325-base-receiver", &[("main.cpp", pre, &moved)], TUS, RULE, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
    assert_eq!(groups(&report), [("derived_indeterminate".into(), operands.into())], "{out:?}");
    assert!(out.stdout.contains("operands unaccounted spelling/destructor-name"), "{out:?}");
    let (out, report) = wp261_run("wp325-selected", &[("main.cpp", pre, &wrong)], TUS, RULE, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
    let findings = groups(&report);
    assert_eq!(
        findings.iter().map(|(kind, name)| (kind.as_str(), name.as_str())).collect::<Vec<_>>(),
        [
            ("changed", "template <class> void legacy::release(legacy::Derived *)"),
            ("derived_indeterminate", operands),
        ],
        "{out:?}"
    );
}

/// Kiln also holds the alias template's written destructor type. The
/// separate Alias substitution stays unread until WP-313.
#[test]
fn wp325_alias_template_destructor_keeps_the_substitution_refusal() {
    let pre = "\
namespace legacy {
template<class T> struct Wrap { ~Wrap() {} };
template<class T> using Alias = Wrap<T>;
void release(Wrap<int> *w) { w->~Alias<int>(); }
}
";
    let post = pre.replace("namespace legacy", "namespace mason");
    clang_accepts("wp325-alias-template-clang", &[pre, &post]);
    let (out, report) =
        wp261_run("wp325-alias-template", &[("main.cpp", pre, &post)], TUS, RULE, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
    let findings = groups(&report);
    assert_eq!(
        findings,
        [("derived_indeterminate".to_owned(), "<substitution kind alias>".to_owned())],
        "{out:?}"
    );
}
