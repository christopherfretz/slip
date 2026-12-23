//! WP-630 (`docs/wp/WP-630.md`, "A known base behind a dependent object"): what the
//! next Kiln pin has to bring back.
use super::wp630_kiln_pin::{ENGINE, refused, run};
use super::*;

/// The judged engine moves a name `legacy::In::Base` after `.` or `->` when the class
/// is a known base of the object, although the object's type is dependent. `this` in a
/// class template with a dependent base beside it, and an object of a local class of a
/// template, are the two carriers.
///
/// Each program moves as a whole, `slip verify` says `verified`, and the image returns
/// 4 as before, with Clang and GCC. That is the answer of Kiln `93c1f65b6`.
///
/// At `301d44dbb` this test FAILS, and it is not to be changed or ignored for that.
/// Since Kiln's WP-5523 such a name has no lookup route, so nothing proposes a new
/// spelling for it. It keeps `legacy::`, does not build after the move, and the engine
/// rejects the image (`use of undeclared identifier 'legacy'`) and publishes nothing.
/// The pin does not land before a front end that brings these programs back.
#[test]
fn wp630_a_known_base_behind_a_dependent_object_moves_in_the_engine() {
    let nested = "namespace legacy { namespace In { struct Base { int m() { return 4; } }; } }\n";
    let inline = nested.replace("namespace In", "inline namespace In");
    let direct = "namespace legacy { struct Base { int m() { return 4; } }; }\n";
    let every = &["c++17", "c++20", "c++23"][..];
    let mut ends = Vec::new();
    for (name, declared, base, standards) in [
        ("direct", direct.to_owned(), "legacy::Base", every),
        ("nested", nested.to_owned(), "legacy::In::Base", &["c++23"]),
        (
            "alias",
            format!("{nested}namespace legacy {{ namespace NA = In; }}\n"),
            "legacy::In::Base",
            &["c++23"],
        ),
        (
            "directive",
            format!("{nested}namespace legacy {{ using namespace In; }}\n"),
            "legacy::In::Base",
            &["c++23"],
        ),
        ("inline", inline, "legacy::In::Base", &["c++23"]),
    ] {
        for (carrier, class, result) in [
            (
                "this",
                format!(
                    "template <class T> struct A {{}};\n\
                     template <class T> struct C : A<T>, {base} {{\n\
                     int g() {{ return this->{base}::m(); }}\n}};"
                ),
                "C<int>{}.g()",
            ),
            (
                "local",
                format!(
                    "template <class T> int g(T) {{\n\
                     struct L : {base} {{}} l;\nreturn l.{base}::m();\n}}"
                ),
                "g(1)",
            ),
        ] {
            let source = format!("{declared}{class}\nint main() {{ return {result}; }}\n");
            for standard in standards {
                let tag = format!("known-base-{carrier}-{name}-{standard}");
                let (patch, report, summary) = run(&tag, standard, ENGINE, &source, "");
                let stop = get_str(&summary, "stop_reason").unwrap().to_owned();
                if stop == "refusal_free" {
                    wp343_verified(&tag, &report, &patch);
                    for line in source.lines().filter(|line| line.contains("legacy")) {
                        let moved = format!("+{}", line.replace("legacy", "acme"));
                        assert!(patch.contains(&moved), "{tag}: `{moved}`:\n{patch}");
                    }
                }
                ends.push((tag, stop));
            }
        }
    }
    assert_eq!(ends.len(), 14);
    ends.retain(|(_, stop)| stop != "refusal_free");
    assert!(ends.is_empty(), "nothing is published for {ends:#?}");
}

/// What the front end records for such a name is what the template's definition finds
/// (`spec/ast.md` §18.16.9 of Kiln). A specialization can find something else, so it is
/// good for a proposal whose image is judged and proves no edit. Without a judge the
/// name stays refused (`route_unseen`) and nothing is written.
#[test]
fn wp630_the_definition_context_proves_no_edit() {
    let base = "namespace legacy { struct Base { int m() { return 4; } }; }\n";
    for (carrier, class, result) in [
        (
            "this",
            "template <class T> struct A {};\n\
             template <class T> struct C : A<T>, legacy::Base {\n\
             int g() { return this->legacy::Base::m(); }\n};",
            "C<int>{}.g()",
        ),
        (
            "local",
            "template <class T> int g(T) {\n\
             struct L : legacy::Base {} l;\nreturn l.legacy::Base::m();\n}",
            "g(1)",
        ),
        (
            "object",
            "struct D : legacy::Base {};\n\
             template <class T> int g(T t) { return t.legacy::Base::m(); }",
            "g(D{})",
        ),
    ] {
        let source = format!("{base}{class}\nint main() {{ return {result}; }}\n");
        for standard in ["c++20", "c++23"] {
            let tag = format!("definition-only-{carrier}-{standard}");
            let (patch, _, summary) = run(&tag, standard, &[], &source, "");
            assert_eq!(patch, "", "{tag}");
            assert_eq!(get_str(&summary, "stop_reason"), Some("base_verified"), "{tag}");
            assert_eq!(refused(&summary, "route_unseen"), Some(1), "{tag}: {summary:?}");
        }
    }
}

/// Known wrong (WP-698), three programs. The class of the object has a dependent base
/// itself. Clang looks the qualifier up in it at instantiation and finds the member of
/// `Hides`, which leads to 50. The engine writes a name that no base hides, and the
/// image returns 4. `slip verify` says `verified`: it does not see the lookup at
/// instantiation. GCC finds the namespace before the edit too, and its value stays.
///
/// Kiln `93c1f65b6` ends the same way. At `301d44dbb` the engine rejects each program.
///
/// Right twins: `this`, whose qualifier Clang does not find in the base, and in each
/// form a base that hides nothing.
#[test]
fn wp630_known_wrong_a_dependent_base_that_hides_the_qualifier() {
    let declared = "namespace legacy {\nstruct B { int m() { return 4; } };\n\
                    struct OB { int m() { return 50; } };\nnamespace In { typedef B IB; }\n}\n";
    let inside = "struct Hides : OB { struct In { typedef OB IB; }; };\nstruct Plain {};\n";
    let outside = "struct Hides : legacy::OB {\nstruct legacy { typedef ::legacy::OB B; };\n};\n\
                   struct Plain {};\n";
    let programs = [
        (
            "local",
            inside,
            "template <class T> int f(T) {\n\
             struct L : T, In::IB {} l;\nreturn l.In::IB::m();\n}",
            "l.legacy::In::IB::m()",
        ),
        (
            "nested",
            inside,
            "template <class T> struct O {\nstruct L : T, In::IB {};\n\
             static int g() { L l; return l.In::IB::m(); }\n};\n\
             template <class T> int f(T) { return O<T>::g(); }",
            "l.legacy::In::IB::m()",
        ),
        (
            "written",
            outside,
            "template <class T> int f(T) {\n\
             struct L : T, ::legacy::B {} l;\nreturn l.legacy::B::m();\n}",
            "l.acme::B::m()",
        ),
        (
            "this",
            inside,
            "template <class T> struct C : T, In::IB {\n\
             int g() { return this->In::IB::m(); }\n};\n\
             template <class T> int f(T) { return C<T>{}.g(); }",
            "this->legacy::In::IB::m()",
        ),
    ];
    for (form, bases, class, moved) in programs {
        for (base, before) in [("Hides", if form == "this" { 4 } else { 50 }), ("Plain", 4)] {
            // `legacy::In` stays, in a header that is only read, or everything moves.
            let (source, dependency) = if form == "written" {
                (format!("{declared}{bases}{class}\nint main() {{ return f({base}{{}}); }}\n"), "")
            } else {
                let source = format!(
                    "#include \"dep/dep.h\"\nnamespace legacy {{\n{bases}{class}\n}}\n\
                     int main() {{ return legacy::f(legacy::{base}{{}}); }}\n"
                );
                (source, declared)
            };
            let tag = format!("hides-{form}-{base}");
            let values = std::cell::RefCell::new(Vec::new());
            let (patch, report, summary) = wp343_run_standard(
                &test_root(&format!("wp630-{tag}")),
                &tag,
                "c++23",
                &[("a.cpp", &source), ("dep/dep.h", dependency)],
                &["a.cpp"],
                false,
                None,
                ENGINE,
                &|src, vfs| {
                    let (main, program) = (src.join("a.cpp"), src.join("program"));
                    let mut image = vec![None];
                    image.extend(vfs.exists().then_some(Some(vfs)));
                    for vfs in image {
                        let value = clang_runs_standard("c++23", &main, &program, vfs);
                        values.borrow_mut().push(value);
                    }
                },
            );
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{tag}");
            wp343_verified(&tag, &report, &patch);
            assert!(patch.contains(moved), "{tag}: {patch}");
            assert_eq!(values.into_inner(), [before, 4], "{tag}");
        }
    }
}
