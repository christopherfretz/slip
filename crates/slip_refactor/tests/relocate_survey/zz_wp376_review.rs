//! Review probes for WP-376: Kiln's dependent-mode associated set on shapes where a
//! dependent member name of a known class template does not name a member class of
//! that template in every specialization. Each expected value is clang 19's ADL
//! verdict for a specialization (see the comment on each shape).

use super::{SurveyFixture, key_of_entity};

const SRC: &str = r"
namespace legacy {
namespace other { struct X {}; template<class U> struct XT {}; }
namespace outer {
  // Inner is the template parameter itself: Holder1<int>::Inner is int.
  template<class T> struct Holder1 { using Inner = T; };
  // Inner is a typedef to a class of another namespace.
  template<class T> struct Holder2 { using Inner = other::X; };
  // Nested is an alias template to a template of another namespace.
  template<class T> struct Holder3 { template<class U> using Nested = other::XT<U>; };
  // Inner is a member class, but a partial specialization declared below
  // (after the hook) makes Holder4<T*>::Inner other::X.
  template<class T> struct Holder4 { struct Inner {}; };
  // A member enumeration.
  template<class T> struct Holder5 { enum E { e0 }; };
}
template<class T> int h1_hook(typename outer::Holder1<T>::Inner) { return 1; }
template<class T> int h2_hook(typename outer::Holder2<T>::Inner) { return 1; }
template<class T, class U>
int h3_hook(typename outer::Holder3<T>::template Nested<U>) { return 1; }
template<class T> int h4_hook(typename outer::Holder4<T>::Inner) { return 1; }
template<class T> int h5_hook(typename outer::Holder5<T>::E) { return 1; }
namespace outer { template<class T> struct Holder4<T*> { using Inner = other::X; }; }
}
";

fn show(fx: &SurveyFixture, name: &str) -> String {
    let sigs = fx.signatures(0, "a.cpp");
    let r = sigs.entries.iter().find(|e| e.name == name).expect(name);
    let mut ents = Vec::new();
    for n in [
        "legacy::outer::Holder1",
        "legacy::outer::Holder2",
        "legacy::outer::Holder3",
        "legacy::outer::Holder4",
        "legacy::outer::Holder5",
        "legacy::other::X",
        "legacy::other::XT",
    ] {
        let k = key_of_entity(fx, 0, "a.cpp", n);
        if r.assoc_entities.contains(&k) {
            ents.push(n.to_string());
        }
    }
    let nss: Vec<String> = r
        .assoc_namespaces
        .iter()
        .map(|p| {
            p.iter().map(|c| String::from_utf8_lossy(c).into_owned()).collect::<Vec<_>>().join("::")
        })
        .collect();
    format!("{name}: unknown={} entities={ents:?} namespaces={nss:?}", r.assoc_unknown)
}

/// Prints every shape's row (run with --nocapture), then checks each against clang 19.
#[test]
fn zz_wp376_dependent_member_shapes() {
    let fx = SurveyFixture::build("zz-wp376", &[("a.cpp", SRC)], &[("a.cpp", &[])], false);
    let rows: Vec<String> = ["h1_hook", "h2_hook", "h3_hook", "h4_hook", "h5_hook"]
        .iter()
        .map(|n| show(&fx, n))
        .collect();
    for r in &rows {
        eprintln!("ROW {r}");
    }
    // clang 19: probe_outer(Holder1<other::X>::Inner{}) is undeclared; nothing is
    // associated by every specialization.
    let mut bad = Vec::new();
    if rows[0].contains("legacy::outer\"") {
        bad.push(&rows[0]);
    }
    // clang 19: probe_outer(Holder2<int>::Inner{}) is undeclared (the argument is other::X).
    if rows[1].contains("legacy::outer\"") {
        bad.push(&rows[1]);
    }
    // clang 19: probe_outer(Holder3<int>::Nested<int>{}) is undeclared (other::XT<int>).
    if rows[2].contains("legacy::outer\"") {
        bad.push(&rows[2]);
    }
    // clang 19: probe_outer(Holder4<int*>::Inner{}) is undeclared (other::X).
    if rows[3].contains("legacy::outer\"") {
        bad.push(&rows[3]);
    }
    assert!(bad.is_empty(), "associated namespaces no specialization guarantees: {bad:#?}");
}

/// The uninstantiated-specialization check must look at every class in Kiln's set, not
/// only the first: here `Base` comes first and `Later<int>` (never instantiated) second.
/// Kills the mutant `set.classes.first()` in place of `set.classes.iter().any(..)`.
#[test]
fn zz_wp376_uninstantiated_spec_not_first_class_is_unknown() {
    const SRC2: &str = r"
namespace legacy {
namespace outer { template<class... Ts> struct Outer {}; }
namespace base { struct Base {}; }
namespace inst { template<class T> struct Later : base::Base {}; }
template<class T> int later2_hook(outer::Outer<T, base::Base, inst::Later<int>>) { return 1; }
}
";
    let fx = SurveyFixture::build("zz-wp376-b", &[("a.cpp", SRC2)], &[("a.cpp", &[])], false);
    let sigs = fx.signatures(0, "a.cpp");
    let r = sigs.entries.iter().find(|e| e.name == "later2_hook").expect("row");
    assert!(r.assoc_unknown, "Later<int> is never instantiated: the row is unknown: {r:#?}");
    assert!(r.assoc_entities.is_empty() && r.assoc_namespaces.is_empty(), "{r:#?}");
}
