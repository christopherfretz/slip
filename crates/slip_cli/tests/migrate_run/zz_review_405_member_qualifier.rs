//! Review probes for WP-567: forms that must still be respelled, and a
//! refused leader whose template argument has to follow a move.
use super::*;

const DEP: &str = "#pragma once\nnamespace legacy {\n\
    template <class> struct X { static int k() { return 1; } };\n\
    struct Y {};\n\
    struct B {\n\
        static int k() { return 4; }\n\
        template <class> static int tk() { return 2; }\n\
        int m() { return 3; }\n\
    };\n\
    struct S : B {};\n\
}\n";
const MOVER: &str = "namespace legacy { int unrelated() { return 0; } }";
const MOVED: &str = "namespace acme { int unrelated() { return 0; } }";

/// Runs the migration; Clang runs both images with `result`. Returns the
/// added lines (without the mover), the first round's sites, verify's report.
fn run(tag: &str, body: &str, result: i32) -> (Vec<String>, Value, Value) {
    let source = format!("#include \"dep/dep.h\"\n{body}\n// apart\n// apart\n{MOVER}\n");
    let (patch, report, summary) = wp343_run_image(
        &format!("zz405-{tag}"),
        &[("a.cpp", &source), ("dep/dep.h", DEP)],
        &["a.cpp"],
        true,
        None,
        &[],
        &|src, vfs| {
            let (main, program) = (src.join("a.cpp"), src.join("program"));
            assert_eq!(clang_runs_fixture(&main, &program, None), result, "{tag}: before");
            assert_eq!(clang_runs_fixture(&main, &program, Some(vfs)), result, "{tag}: after");
        },
    );
    let mut lines: Vec<String> = patch
        .lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .map(|l| l[1..].to_owned())
        .collect();
    if let Some(at) = lines.iter().position(|l| l == MOVED) {
        lines.remove(at);
    }
    let sites = get_field(&rounds_of(&summary)[0], "sites_by_reason").unwrap().clone();
    eprintln!(
        "ZZ405 {tag}: stop={:?} verdict={:?}\n  lines={lines:?}\n  sites={sites:?}",
        get_str(&summary, "stop_reason"),
        get_str(&report, "verdict")
    );
    (lines, sites, report)
}

const DMQ: &str = "spell_rejected:dependent_member_qualifier";

/// A non-dependent object inside a template: resolved at the definition, so
/// it must still be respelled.
#[test]
fn zz405_nondependent_object_in_a_template_is_respelled() {
    let body = "namespace legacy { template <class T> int f(T *) \
                { S s; S *p = &s; return p->B::k(); } }\n\
                int main() { int i = 0; return legacy::f(&i); }";
    let (lines, sites, report) = run("nondep-in-template", body, 4);
    assert_eq!(get_u64(&sites, DMQ), None, "{sites:?}");
    assert!(lines.iter().any(|l| l.contains("p->::legacy::B::k()")), "{lines:?}");
    wp343_verified("nondep-in-template", &report, &lines.join("\n"));
}

/// A name inside the template arguments of a dependent member template call
/// is an ordinary lookup and must still be respelled.
#[test]
fn zz405_argument_of_a_dependent_member_template_call_is_respelled() {
    let body = "namespace legacy { template <class T> int f(T *p) \
                { return p->template tk<Y>(); } }\n\
                int main() { legacy::B s; return legacy::f(&s); }";
    let (lines, sites, report) = run("member-template-arg", body, 2);
    assert_eq!(get_u64(&sites, DMQ), None, "{sites:?}");
    assert!(lines.iter().any(|l| l.contains("tk<::legacy::Y>()")), "{lines:?}");
    wp343_verified("member-template-arg", &report, &lines.join("\n"));
}

/// The leader is refused, but its argument names a class that moves: the held
/// template must still name it (respelled, or held with it), and the image
/// must be the same program.
#[test]
fn zz405_refused_leader_with_a_moving_argument() {
    let body = "namespace legacy { struct M {}; }\n// apart\n// apart\n\
                namespace legacy { template <class T> int f(T *p) \
                { return p->X<M>::k(); } }\n\
                int main() { legacy::X<legacy::M> s; return legacy::f(&s); }";
    let (lines, sites, report) = run("leader-held-arg-moves", body, 1);
    assert_eq!(get_u64(&sites, DMQ), Some(1), "{sites:?}");
    wp343_verified("leader-held-arg-moves", &report, &lines.join("\n"));
}

/// `this->B::m()` in a class template whose base `B` is not dependent:
/// records what is decided (informational).
#[test]
fn zz405_this_with_a_nondependent_base_records_the_outcome() {
    let body = "namespace legacy { template <class T> struct D : B \
                { int g() { return this->B::m(); } }; }\n\
                int main() { legacy::D<int> d; return d.g(); }";
    let (lines, sites, report) = run("this-nondep-base", body, 3);
    eprintln!("ZZ405 this-nondep-base dmq={:?}", get_u64(&sites, DMQ));
    if !lines.is_empty() {
        wp343_verified("this-nondep-base", &report, &lines.join("\n"));
    }
}

/// Like [`run`] with options and no stop assertion.
fn run_with(tag: &str, body: &str, result: i32, options: &[&str]) -> (Vec<String>, Value, Value) {
    let source = format!("#include \"dep/dep.h\"\n{body}\n// apart\n// apart\n{MOVER}\n");
    let (patch, report, summary) = wp343_run_image(
        &format!("zz405-{tag}"),
        &[("a.cpp", &source), ("dep/dep.h", DEP)],
        &["a.cpp"],
        true,
        None,
        options,
        &|src, vfs| {
            let (main, program) = (src.join("a.cpp"), src.join("program"));
            assert_eq!(clang_runs_fixture(&main, &program, None), result, "{tag}: before");
            assert_eq!(clang_runs_fixture(&main, &program, Some(vfs)), result, "{tag}: after");
        },
    );
    let lines: Vec<String> = patch
        .lines()
        .filter(|l| l.starts_with('+') && !l.starts_with("+++"))
        .map(|l| l[1..].to_owned())
        .filter(|l| l != MOVED)
        .collect();
    let sites = get_field(&rounds_of(&summary)[0], "sites_by_reason").unwrap().clone();
    eprintln!(
        "ZZ405 {tag}: stop={:?} verdict={:?}\n  lines={lines:?}\n  sites={sites:?}",
        get_str(&summary, "stop_reason"),
        get_str(&report, "verdict")
    );
    (lines, sites, report)
}

/// Kiln's other answers (a dependent call has no one projected owner) must not
/// hold a name: a qualified dependent call to a moving function is respelled.
#[test]
fn zz405_dependent_qualified_call_is_still_respelled() {
    let body = "namespace legacy { int h(int v) { return v + 4; } }\n// apart\n// apart\n\
                namespace legacy { template <class T> int f(T t) { return legacy::h(t); } }\n\
                int main() { return legacy::f(1); }";
    let (lines, sites, _) = run_with("dependent-call", body, 5, &[]);
    assert_eq!(get_u64(&sites, DMQ), None, "{sites:?}");
    assert!(lines.iter().any(|l| l.contains("acme::h(t)")), "{lines:?}");
    let body = "namespace legacy { struct Q { static int h(int v) { return v + 4; } }; }\n\
                // apart\n// apart\n\
                namespace legacy { template <class T> int f(T t) { return legacy::Q::h(t); } }\n\
                int main() { return legacy::f(1); }";
    let (lines, sites, _) = run_with("dependent-member-call", body, 5, &[]);
    assert_eq!(get_u64(&sites, DMQ), None, "{sites:?}");
    assert!(lines.iter().any(|l| l.contains("acme::Q::h(t)")), "{lines:?}");
}

/// Destructor names on a dependent object under the site ladders: nothing is
/// respelled.
#[test]
fn zz405_destructor_names_under_the_ladders_are_never_respelled() {
    let ladders = ["--site-ladders", "--judge-rounds", "10"];
    for (tag, expr) in [("ladder-dtor", "(p->~B(), 7)"), ("ladder-qdtor", "(p->B::~B(), 7)")] {
        let body = format!(
            "namespace legacy {{ template <class T> int f(T *p) {{ return {expr}; }} }}\n\
             int main() {{ legacy::B s; return legacy::f(&s); }}"
        );
        let (lines, _, _) = run_with(tag, &body, 7, &ladders);
        assert!(lines.iter().all(|l| !l.contains("::legacy::B::~B") && !l.contains("~::")), "{lines:?}");
        assert!(lines.iter().all(|l| !l.contains("p->::")), "{lines:?}");
    }
}

/// More rows where Kiln's owner query may answer another refusal: a dependent
/// nested type and a dependent template-id call must still be respelled.
#[test]
fn zz405_other_dependent_names_are_still_respelled() {
    let body = "namespace legacy { template <class T> struct Tr { using type = int; };\n\
                template <class T> int tf() { return 5; } }\n// apart\n// apart\n\
                namespace legacy { template <class T> int f(T) \
                { typename legacy::Tr<T>::type v = 0; return v + legacy::tf<T>(); } }\n\
                int main() { return legacy::f(1); }";
    let (lines, sites, _) = run_with("dependent-type-and-call", body, 5, &[]);
    assert_eq!(get_u64(&sites, DMQ), None, "{sites:?}");
    assert!(lines.iter().any(|l| l.contains("acme::Tr<T>") && l.contains("acme::tf<T>()")), "{lines:?}");
}
