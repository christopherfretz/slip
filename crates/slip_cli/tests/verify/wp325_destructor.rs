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

/// Kiln §18.4 (WP-4668, WP-4721): a qualified destructor name keeps its
/// alias binding in the companion Type row, whether it resolves at the
/// definition or only in the specialisation.
#[test]
fn wp325_qualified_destructor_alias_is_a_difference() {
    let pre = "\
namespace legacy {
struct Impl { ~Impl() {} using First = Impl; using Second = Impl; };
template<class T> void plain(Impl *p) { p->Impl::~First(); }
template<class T> void dependent(T *p) { p->T::~First(); }
void use(Impl *p) { plain<int>(p); dependent(p); }
}
";
    let moved = pre.replace("namespace legacy", "namespace mason");
    let plain = moved.replace("p->Impl::~First()", "p->Impl::~Second()");
    let dependent = moved.replace("p->T::~First()", "p->T::~Second()");
    clang_accepts("wp325-qualified-clang", &[pre, &moved, &plain, &dependent]);
    let (out, report) = wp261_run("wp325-qualified", &[("main.cpp", pre, &moved)], TUS, RULE, None);
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
    assert!(groups(&report).is_empty(), "{out:?}");

    for (name, wrong, expect) in [
        (
            "wp325-qualified-plain",
            &plain,
            &[(
                "derived_changed",
                "template <class> void legacy::plain(legacy::Impl *)::<operands>",
            )][..],
        ),
        (
            "wp325-qualified-dependent",
            &dependent,
            &[
                ("changed", "template <class> void legacy::dependent(type-parameter-0-0 *)"),
                (
                    "derived_changed",
                    "legacy::dependent<legacy::Impl>(legacy::Impl *)::<definition>::<operands>",
                ),
            ][..],
        ),
    ] {
        let (out, report) = wp261_run(name, &[("main.cpp", pre, wrong)], TUS, RULE, None);
        assert_verdict(&out, &report, "not_verified");
        assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
        let findings = groups(&report);
        assert_eq!(
            findings.iter().map(|(kind, name)| (kind.as_str(), name.as_str())).collect::<Vec<_>>(),
            expect,
            "{name}: {out:?}"
        );
    }
}

/// Kiln WP-4715 preserves the written type across the derived-to-base cast.
/// The changed selected destructor is an independent finding.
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
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
    assert!(groups(&report).is_empty(), "{out:?}");
    let (out, report) = wp261_run("wp325-selected", &[("main.cpp", pre, &wrong)], TUS, RULE, None);
    assert_verdict(&out, &report, "not_verified");
    assert_eq!(states(&report), [0, 0, 1, 0, 0, 0, 0]);
    let findings = groups(&report);
    assert_eq!(
        findings.iter().map(|(kind, name)| (kind.as_str(), name.as_str())).collect::<Vec<_>>(),
        [
            ("changed", "template <class> void legacy::release(legacy::Derived *)"),
            ("derived_changed", operands),
        ],
        "{out:?}"
    );
}

/// Kiln also holds the alias template's written destructor type. WP-313
/// compares the separate Alias substitution record.
#[test]
fn wp325_alias_template_destructor_compares_its_substitution() {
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
    assert_verdict(&out, &report, "verified");
    assert_eq!(states(&report), [1, 0, 0, 0, 0, 0, 0]);
    assert!(groups(&report).is_empty(), "{out:?}");
}
