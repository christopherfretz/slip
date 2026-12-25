//! A reflection of a declaration that is no type, in a constant (WP-772,
//! `spec/digest-kinds.md` §10.8).
//!
//! In the wrong image the namespace is renamed and the name in the `^^` is
//! not qualified, so it names another entity, 50 for 7. In the right one it is
//! `^^::name`. g++ 16.1 gives the values, with `-std=c++26 -freflection`;
//! where `g++-16` is not installed the images are not run, which the test
//! prints, and verify's answer is checked all the same.
use std::fmt::Write as _;
use std::fs;

use super::{case_scratch::Scratch, common, path_str, proc, run};

/// Each kind: the name its function has after `of_`, its declaration, and what the `^^` names.
const KINDS: [(&str, &str, &str); 13] = [
    ("function", "void function(int);", "function"),
    ("variable", "extern int variable;", "variable"),
    ("namespace", "namespace inner { struct In; }", "inner"),
    ("namespace_alias", "namespace aliased { struct In; } namespace other = aliased;", "other"),
    ("data_member", "struct A { int k, data; };", "A::data"),
    ("static_member", "struct B { static int fixed; };", "B::fixed"),
    ("member_function", "struct C { void method(); };", "C::method"),
    ("enumerator", "enum class E { zero, one };", "E::one"),
    ("class_template", "template <class T> struct Class;", "Class"),
    ("function_template", "template <class T> void call(T);", "call"),
    ("concept", "template <class T> concept Any = true;", "Any"),
    ("function_specialisation", "template <class T> void made(T);", "made<int>"),
    ("variable_specialisation", "template <class T> extern int object;", "object<int>"),
];

/// The program with the moved functions in `space`; `^^` is followed by
/// `scope` in them. The names are in `dep/d.h`, which nothing edits.
fn program(space: &str, scope: &str) -> String {
    let mut text = "#include \"dep/d.h\"\ntemplate <auto R> constexpr int Q = 0;\n".to_owned();
    let mut sum = String::new();
    for (kind, _, name) in KINDS {
        write!(
            text,
            "template <> constexpr int Q<^^::{name}> = 7;\n\
             template <> constexpr int Q<^^acme::{name}> = 50;\n\
             namespace {space} {{ int of_{kind}() {{ return Q<^^{scope}{name}>; }} }}\n"
        )
        .unwrap();
        write!(sum, " + {space}::of_{kind}()").unwrap();
    }
    writeln!(text, "int main() {{ return (0{sum}) / {}; }}", KINDS.len()).unwrap();
    text
}

#[test]
fn a_reflected_declaration_is_compared_by_the_entity() {
    let declared = KINDS.map(|(_, declared, _)| declared).join("\n");
    let names = format!("{declared}\nnamespace acme {{\n{declared}\n}}\n");
    for (image, scope, value) in [("wrong", "", 50), ("right", "::", 7)] {
        let work = Scratch::from_root(common::work_root, &format!("reflections-{image}"))
            .unwrap()
            .canonicalized()
            .unwrap();
        let texts = [("pre", program("legacy", ""), 7), ("post", program("acme", scope), value)];
        for (side, text, value) in texts {
            let source = work.join(side).join("a.cpp");
            fs::create_dir_all(work.join(side).join("dep")).unwrap();
            fs::write(work.join(side).join("dep/d.h"), &names).unwrap();
            fs::write(&source, text).unwrap();
            if !proc::tool("g++-16").arg("--version").output().is_ok_and(|o| o.status.success()) {
                eprintln!("no g++-16: its half is SKIPPED");
                continue;
            }
            let executable = work.join(format!("{side}.out"));
            let mut gcc = proc::tool("g++-16");
            gcc.args(["-std=c++26", "-freflection", "-w", "-o"]).arg(&executable).arg(&source);
            let built = gcc.output().unwrap();
            assert!(built.status.success(), "{}", String::from_utf8_lossy(&built.stderr));
            let exit = proc::program(&executable).status().unwrap().code();
            assert_eq!(exit, Some(value), "{image}: the {side}-image");
        }
        fs::write(work.join("rule"), "relocate legacy => :: acme\n").unwrap();
        fs::write(work.join("std"), "c++26").unwrap();
        let r = run(path_str(&work), &work.join("verify"));
        assert!(r.refused.is_empty() && r.declare_error.is_none(), "{image}: {r:?}");
        if value == 7 {
            assert!(r.accepted(), "{image}: {r:?}");
            continue;
        }
        assert_eq!((r.verdict.as_str(), r.tier.0), ("not_verified", 0), "{r:?}");
        for (kind, ..) in KINDS {
            let row = ("changed".to_owned(), format!("legacy::of_{kind}()"));
            assert!(r.findings.contains(&row), "no row {row:?}: {r:?}");
        }
        assert!(r.causes.is_empty(), "{r:?}");
    }
}

/// A loss: the front end gives no account of a substitution by a reflection,
/// as it does by a value. The right image of a program that substitutes one
/// into an alias template, a constraint or a partial specialisation is
/// accepted by its outcome only, so the verdict is `not_verified`.
#[test]
fn known_loss_a_substitution_by_a_reflection_is_accepted_by_outcome_only() {
    const HEAD: &str = "namespace legacy { struct T {}; }\n\
        template <auto R> struct X { static constexpr int v = 50; };\n\
        template <> struct X<^^legacy::T> { static constexpr int v = 7; };\n";
    for (name, declared, used, rows) in [
        (
            "alias",
            "template <auto R> using AX = X<R>;",
            "AX<^^legacy::T>::v",
            &["bindings in alias AX<^^legacy::T>"][..],
        ),
        (
            "constraint",
            "template <auto R> concept Is = X<R>::v == 7;\n\
             template <auto R> int g() { return 50; }\n\
             template <auto R> requires Is<R> int g() { return 7; }",
            "g<^^legacy::T>()",
            &[
                "bindings in the satisfaction of Is<^^legacy::T>",
                "bindings in the satisfaction of template <auto> requires Is<R> int g()<^^legacy::T>",
            ],
        ),
        (
            "partial",
            "template <auto R, class U> struct Y { static constexpr int v = 50; };\n\
             template <class U> struct Y<^^legacy::T, U> { static constexpr int v = 7; };",
            "Y<^^legacy::T, int>::v",
            &["bindings in the match of Y<^^legacy::T, type-parameter-0-0> for <^^legacy::T, int>"],
        ),
    ] {
        let work = Scratch::from_root(common::work_root, &format!("reflections-{name}"))
            .unwrap()
            .canonicalized()
            .unwrap();
        let text = format!(
            "{HEAD}{declared}\nnamespace legacy {{ int h() {{ return {used}; }} }}\n\
             int main() {{ return legacy::h(); }}\n"
        );
        for (side, text) in [("pre", text.clone()), ("post", text.replace("legacy", "acme"))] {
            fs::create_dir_all(work.join(side)).unwrap();
            fs::write(work.join(side).join("a.cpp"), text).unwrap();
        }
        fs::write(work.join("rule"), "relocate legacy => :: acme\n").unwrap();
        fs::write(work.join("std"), "c++26").unwrap();
        let r = run(path_str(&work), &work.join("verify"));
        assert_eq!((r.verdict.as_str(), r.tier), ("not_verified", (1, 1)), "{name}: {r:?}");
        let expected =
            rows.iter().map(|row| ("derived_indeterminate".to_owned(), (*row).to_owned()));
        assert_eq!(r.findings, expected.collect::<Vec<_>>(), "{name}: {r:?}");
        let causes =
            |(_, cause): &(String, String)| cause == "unaccounted substitution/unaccounted";
        assert!(r.group_causes.iter().all(causes), "{name}: {r:?}");
    }
}
