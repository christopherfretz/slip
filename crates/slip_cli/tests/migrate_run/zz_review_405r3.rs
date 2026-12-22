//! Review probes for WP-567 round 3.
use super::*;

const DEP: &str = "#pragma once\nnamespace legacy {\n\
    template <class> struct X { static int k() { return 1; } };\n\
    template <class> struct TB { static int k() { return 6; } };\n\
    struct Y {};\n\
    struct B {\n static int k() { return 4; }\n template <class> static int tk() { return 2; }\n int m() { return 3; }\n int d = 9;\n };\n\
    using A = B;\n struct S : B {};\n\
    namespace in { struct Z { static int k() { return 5; } }; }\n}\nnamespace other { struct Y {}; }\n";
const MOVER: &str = "namespace legacy { int unrelated() { return 0; } }";

fn probe(tag: &str, dep: &str, body: &str, policy: &str) {
    let scratch = test_root(&format!("zz405r3-policy-{tag}"));
    fs::create_dir_all(&scratch).unwrap();
    let policy_path = scratch.join("policy");
    fs::write(&policy_path, policy).unwrap();
    for (mode, options) in [
        ("ordinary", &[][..]),
        ("judged", &["--judge-rounds", "4"][..]),
        ("ladders3", &["--site-ladders"][..]),
        ("ladders", &["--site-ladders", "--judge-rounds", "10"][..]),
        ("noalias", &["--site-ladders", "--judge-rounds", "10", "--no-old-spelling-aliases"][..]),
    ] {
        let mut options = options.to_vec();
        if !policy.is_empty() {
            options.extend(["--policy", policy_path.to_str().unwrap()]);
        }
        let source = format!("#include \"dep/dep.h\"\n{body}\n// apart\n// apart\n{MOVER}\n");
        let name = format!("zz405r3-{tag}-{mode}");
        let done = std::panic::catch_unwind(|| {
            wp343_run_image(
                &name,
                &[("a.cpp", &source), ("dep/dep.h", dep)],
                &["a.cpp"],
                false,
                None,
                &options,
                &|_, _| (),
            )
        });
        let Ok((patch, report, summary)) = done else {
            eprintln!("ZZ {tag} {mode}: PANIC");
            continue;
        };
        let lines: Vec<_> =
            patch.lines().filter(|l| l.starts_with('+') && !l.starts_with("+++")).collect();
        eprintln!(
            "ZZ {tag} {mode}: stop={:?} verdict={:?} aliases={:?} sites={:?}\n{}",
            get_str(&summary, "stop_reason"),
            get_str(&report, "verdict"),
            get_u64(&summary, "alias_count"),
            get_field(&rounds_of(&summary)[0], "sites_by_reason"),
            lines.join("\n")
        );
    }
}

fn template(expr: &str, object: &str) -> String {
    format!(
        "namespace legacy {{ template <class T> int f(T *p) {{ return {expr}; }} }}\n\
         int main() {{ {object} s; return legacy::f(&s); }}"
    )
}

#[test]
fn zz405r3_every_brief_form() {
    let own = |arg: &str| {
        format!(
            "struct Own : legacy::X<{arg}> {{ using Arg = {arg}; template <class> struct X {{ static int k() {{ return 2; }} }}; }};\n"
        )
    };
    let own_plain = "struct Own : legacy::X<legacy::Y> { using Arg = legacy::Y; };\n";
    probe(
        "v1",
        DEP,
        &format!("{}{}", own("legacy::Y"), template("p->X<legacy::Y>::k()", "Own")),
        "",
    );
    probe(
        "v2",
        DEP,
        "namespace legacy { template <class T> int f(T *p) { return p->X<legacy::Y>::k(); } }\nint main() { return 0; }",
        "",
    );
    probe(
        "v3",
        DEP,
        &format!("{own_plain}{}", template("p->template X<typename T::Arg>::k()", "Own")),
        "",
    );
    probe("v4", DEP, &format!("{}{}", own("int"), template("p->X<int>::k()", "Own")), "");
    probe("class", DEP, &template("p->B::k()", "legacy::S"), "");
    probe("ns", DEP, &template("p->in::Z::k()", "legacy::in::Z"), "");
    probe("dot", DEP, &template("(*p).B::k()", "legacy::S"), "");
    probe(
        "thisbase",
        DEP,
        "namespace legacy { template <class T> struct D : T { int g() { return this->B::m(); } }; }\nint main() { legacy::D<legacy::B> d; return d.g(); }",
        "",
    );
    probe("dtor", DEP, &template("(p->~B(), 7)", "legacy::B"), "");
    probe("qdtor", DEP, &template("(p->B::~B(), 7)", "legacy::B"), "");
    probe(
        "concrete",
        DEP,
        "namespace legacy { int f() { S s; S *p = &s; return p->B::k(); } }\nint main() { return legacy::f(); }",
        "",
    );
    probe(
        "rooted",
        DEP,
        "namespace legacy { struct M { static int k() { return 8; } };\ntemplate <class T> int f(T *p) { return p->::legacy::M::k(); } }\nint main() { legacy::M s; return legacy::f(&s); }",
        "",
    );
}

/// The member qualifier begins with the old root and its class moves: only an
/// alias can serve the name as written.
#[test]
fn zz405r3_member_qualifier_through_an_alias() {
    let m = "namespace legacy { struct M { static int k() { return 8; } }; }\n// apart\n";
    probe(
        "lead",
        DEP,
        &format!(
            "{m}namespace app {{ template <class T> int f(T *p) {{ return p->legacy::M::k(); }} }}\nint main() {{ legacy::M s; return app::f(&s); }}"
        ),
        "",
    );
    // The object's class has a `legacy` of its own, and both `M` are bases.
    let own = "struct Base { struct legacy { struct M { static int k() { return 2; } }; }; };\nstruct Own : Base, Base::legacy::M, legacy::M {};\n";
    probe(
        "leadown",
        DEP,
        &format!(
            "{m}{own}namespace app {{ template <class T> int f(T *p) {{ return p->legacy::M::k(); }} }}\nint main() {{ Own s; return app::f(&s); }}"
        ),
        "",
    );
    probe(
        "leadtmpl",
        DEP,
        "namespace legacy { template <class> struct MT { static int k() { return 8; } }; struct MY {}; }\n// apart\nnamespace app { template <class T> int f(T *p) { return p->legacy::template MT<legacy::MY>::k(); } }\nint main() { legacy::MT<legacy::MY> s; return app::f(&s); }",
        "",
    );
    probe(
        "leadinner",
        DEP,
        "namespace legacy { namespace n { struct M { static int k() { return 8; } }; } }\n// apart\nnamespace app { template <class T> int f(T *p) { return p->legacy::n::M::k(); } }\nint main() { legacy::n::M s; return app::f(&s); }",
        "",
    );
}

/// The name Kiln refuses though it follows no `.` or `->`.
#[test]
fn zz405r3_qualifier_in_a_class_with_a_dependent_base() {
    let m = "namespace legacy { struct M { int m() { return 3; } static int k() { return 8; } static constexpr int v = 5; int d = 9; }; template <class> struct MT { static int k() { return 6; } }; }\n// apart\n";
    for (tag, expr, base) in [
        ("implthis", "legacy::M::m()", "legacy::M"),
        ("implstatic", "legacy::M::k()", "legacy::S"),
        ("implvalue", "legacy::M::v", "legacy::S"),
        ("impldata", "legacy::M::d", "legacy::M"),
        ("impltmpl", "legacy::MT<int>::k()", "legacy::S"),
        ("implbound", "legacy::MT<T>::k()", "legacy::S"),
    ] {
        probe(
            tag,
            DEP,
            &format!(
                "{m}namespace app {{ template <class T> struct D : T {{ int g() {{ return {expr}; }} }}; }}\nint main() {{ app::D<{base}> d; return d.g(); }}"
            ),
            "",
        );
    }
    // The limit's program with a class of a read-only `legacy`, static member.
    probe(
        "limitstatic",
        DEP,
        "namespace legacy { template <class T> struct D : T { int g() { return B::k(); } }; }\nint main() { legacy::D<legacy::S> d; return d.g(); }",
        "",
    );
    probe(
        "limitmember",
        DEP,
        "namespace legacy { template <class T> struct D : T { int g() { return B::m(); } }; }\nint main() { legacy::D<legacy::B> d; return d.g(); }",
        "",
    );
}

/// The own-rule cases with aliases on.
#[test]
fn zz405r3_set_moved_in_part_using_with_aliases() {
    let dep = format!(
        "{DEP}namespace legacy {{ inline int h(char) {{ return 7; }} inline int h(double *) {{ return 8; }} }}\n"
    );
    let other = "namespace other { inline int h(double) { return 2; } }\n";
    let uses =
        "namespace app { using legacy::h; }\nint main() { return app::h(1) * 10 + app::h(1.0); }";
    probe(
        "usingpolicy",
        DEP,
        &format!(
            "{other}namespace legacy {{ inline int h(int) {{ return 1; }} }}\n// apart\nnamespace legacy {{ inline int h(long) {{ return 3; }} using other::h; }}\n// apart\n{uses}"
        ),
        "stay legacy::h(long)\n",
    );
    probe(
        "usingheader",
        &dep,
        &format!(
            "{other}namespace legacy {{ inline int h(int) {{ return 1; }} using other::h; }}\n// apart\n{uses}"
        ),
        "",
    );
}
