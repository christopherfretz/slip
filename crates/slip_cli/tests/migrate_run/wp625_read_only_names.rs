//! WP-625 (`spec/landed/migrate/WP-625.md`, "A refused name that a read-only file also
//! declares"): the read-only declaration stays by itself and is no pin. An owned
//! declaration of the same unit in the translation unit is one, as before.
use super::wp625_single_sites::{LADDERS, ORDINARY, OTHER, OTHER_MOVED, Ran, ran};
use super::wp625_text_stays::reported_in;
use super::*;

/// The read-only `dep/dep.h`, the owned `own.h` that includes it, and `m.cpp`.
type Program<'a> = (&'a str, &'a str, &'a str);
/// A path and its text.
type File<'a> = (&'a str, &'a str);
/// A file, the right text in it and the wrong one.
type Edit<'a> = (&'a str, &'a str, &'a str);
/// A tag, `dep/dep.h`, `own.h`, `main`, the result and the lines the run adds.
type OwnedForm<'a> = (&'a str, String, String, &'a str, i32, Vec<String>);
/// A tag, the files, the result, the edits that make the image wrong and its rows.
type Wrong<'a> = (&'a str, &'a [File<'a>], i32, &'a [Edit<'a>], &'a [&'a str]);
/// As [`Wrong`], with the inner header and the program for the files.
type Inner<'a> = (&'a str, &'a str, Program<'a>, i32, &'a [Edit<'a>], &'a [&'a str]);
/// A tag, the files, the result and the lines the run adds.
type Form<'a> = (&'a str, &'a [File<'a>], i32, &'a [&'a str]);

/// The run of `program`, which returns `result` before and after. `inner` is the text of
/// an owned header that `own.h` includes before `dep/dep.h`, if any.
fn names_run(
    tag: &str,
    run: (&[&str], &str),
    inner: &str,
    (dep, own, main): Program<'_>,
    result: i32,
) -> Ran {
    let include = if inner.is_empty() { "" } else { "#include \"own0.h\"\n" };
    let inner = format!("#pragma once\n{inner}\n");
    let dep = format!("#pragma once\n{dep}\n");
    let own = format!("#pragma once\n{include}#include \"dep/dep.h\"\n{own}\n");
    let main = format!("#include \"own.h\"\n{main}\n");
    let mut files =
        vec![("dep/dep.h", dep.as_str()), ("own.h", &own), ("m.cpp", &main), ("b.cpp", OTHER)];
    if !include.is_empty() {
        files.push(("own0.h", &inner));
    }
    ran(tag, run, &files, "", result)
}

const USING: &str =
    "namespace other { inline int f(long) { return 1; } }\nnamespace legacy { using other::f; }";
const OWN: &str =
    "namespace legacy { inline int f(int) { return 2; } inline int g() { return 5; } }";
const OWN_KEPT: &str = "namespace acme { } namespace legacy { inline int f(int) { return 2; } } \
     namespace acme { inline int g() { return 5; } }";
const MAIN: &str = "#define F() legacy::f\nint main() { return F()(1) + legacy::g(); }";
const MAIN_MOVED: &str = "int main() { return F()(1) + acme::g(); }";
const THIRD: &str = "namespace third { enum class E { a = 7 }; inline int k(int) { return 7; } \
     inline int k(long) { return 8; } }\n";

/// Each form ended the ordinary run with `unit_unknown`: the refused name finds a
/// declaration of a read-only file beside an owned one, and both were pins.
#[test]
fn wp625_a_name_a_read_only_file_declares_too_does_not_stop_the_run() {
    let enumerator =
        "namespace third { enum class E { a = 7 }; }\nnamespace legacy { using third::E::a; }";
    let own_enum = "namespace legacy { using enum third::E; inline int g() { return 5; } }";
    let forms: [(&str, Program<'_>, i32, &[&str]); 6] = [
        ("macro", (USING, OWN, MAIN), 7, &[MAIN_MOVED, OWN_KEPT]),
        (
            "comment",
            (USING, OWN, "int main() { return legacy::/*c*/f(1) + legacy::g(); }"),
            7,
            &["int main() { return legacy::/*c*/f(1) + acme::g(); }", OWN_KEPT],
        ),
        (
            "header",
            (
                USING,
                "#define F() legacy::f\nnamespace legacy { inline int f(int) { return 2; } \
                 inline int g() { return F()(1); } }",
                "int main() { return legacy::g() + 4; }",
            ),
            6,
            &[
                "int main() { return acme::g() + 4; }",
                "namespace acme { } namespace legacy { inline int f(int) { return 2; } } \
                 namespace acme { inline int g() { return F()(1); } }",
            ],
        ),
        (
            "enumerator-macro",
            (
                enumerator,
                own_enum,
                "#define A() legacy::a\n\
                 int main() { return static_cast<int>(A()) + legacy::g(); }",
            ),
            12,
            &[],
        ),
        (
            "enumerator-comment",
            (
                enumerator,
                own_enum,
                "int main() { return static_cast<int>(legacy::/*c*/a) + legacy::g(); }",
            ),
            12,
            &[],
        ),
        (
            "enumerator-directive",
            (
                enumerator,
                own_enum,
                "int main() { using namespace legacy; return static_cast<int>(a/*c*/) + g(); }",
            ),
            12,
            &[],
        ),
    ];
    for (form, program, result, lines) in forms {
        for standard in ["c++20", "c++23"] {
            let tag = format!("names-{form}-{standard}");
            let ran = names_run(&tag, (ORDINARY, standard), "", program, result);
            let lines: Vec<&str> = [OTHER_MOVED].into_iter().chain(lines.iter().copied()).collect();
            ran.publishes(&tag, &lines);
        }
    }
}

/// Twins of one translation unit in which an owned file writes the unit too. The owned
/// text keeps its pin and stays beside its reader, whatever the read-only file writes: a
/// redeclared function, enumeration or enumerator, a using-declaration a macro of the
/// read-only file writes in the owned one, and a namespace alias. Where only the
/// read-only file writes it, through a macro of the owned file, a `using enum` or an
/// alias, it is no pin and everything owned moves.
#[test]
#[allow(clippy::too_many_lines)]
fn wp625_an_owned_declaration_of_the_unit_is_still_a_pin() {
    let k_main = "#define K() legacy::k\nint main() { return K()(1) + legacy::g(); }";
    let k_moved = "int main() { return K()(1) + acme::g(); }";
    let a_main =
        "#define A() legacy::a\nint main() { return static_cast<int>(A()) + legacy::g(); }";
    let a_moved = "int main() { return static_cast<int>(A()) + acme::g(); }";
    let g = "inline int g() { return 5; }";
    let g_moved = "namespace acme { inline int g() { return 5; } }";
    let own = |text: &str| format!("namespace legacy {{ {text} {g} }}");
    let kept = |text: &str| {
        format!("namespace acme {{ }} namespace legacy {{ {text} }} namespace acme {{ {g} }}")
    };
    let third = |text: &str| format!("{THIRD}{text}");
    let f = "inline int f(int) { return 2; }";
    let e = "enum class E : int { a = 7 };";
    let after =
        format!("{MAIN}\nnamespace legacy {{ using other::f; int z() {{ return f(1); }} }}");
    let forms: [OwnedForm<'_>; 11] = [
        // Declared in both kinds of file.
        (
            "function",
            "namespace legacy { int f(int); }".into(),
            own(f),
            MAIN,
            7,
            vec![MAIN_MOVED.into(), kept(f)],
        ),
        (
            "enumeration",
            "namespace legacy { enum class E : int; }".into(),
            own(e),
            "#define A() legacy::E::a\n\
             int main() { return static_cast<int>(A()) + legacy::g(); }",
            12,
            vec![a_moved.into(), kept(e)],
        ),
        (
            "enumerator",
            third("namespace legacy { using third::E::a; }"),
            own("using third::E::a;"),
            a_main,
            12,
            vec![a_moved.into(), kept("using third::E::a;")],
        ),
        // The owned declaration comes after the use, in the same file or another.
        (
            "after-the-use",
            USING.into(),
            own(f),
            &after,
            7,
            vec![
                MAIN_MOVED.into(),
                "namespace acme { } namespace legacy { using other::f; } \
                 namespace acme { int z() { return ::legacy::f(1); } }"
                    .into(),
                kept(f),
            ],
        ),
        (
            "after-the-use-in-its-file",
            USING.into(),
            format!(
                "#define F() legacy::f\n\
                 namespace legacy {{ {f} inline int g() {{ return F()(1); }} using other::f; }}"
            ),
            "int main() { return legacy::g(); }",
            2,
            vec![
                "int main() { return acme::g(); }".into(),
                format!(
                    "namespace acme {{ }} namespace legacy {{ {f} }} \
                     namespace acme {{ inline int g() {{ return F()(1); }} }} \
                     namespace legacy {{ using other::f; }} namespace acme {{ }}"
                ),
            ],
        ),
        // A macro of one file, invoked in the other: the invocation decides.
        (
            "read-only-macro",
            third(
                "#define U using third::k;\nnamespace legacy { inline int k(char) { return 9; } }",
            ),
            format!("namespace legacy {{ U }}\nnamespace legacy {{ {g} }}"),
            k_main,
            12,
            vec![k_moved.into(), g_moved.into()],
        ),
        (
            "both-macro",
            third("#define U using third::k;\nnamespace legacy { U }"),
            format!("namespace legacy {{ U }}\nnamespace legacy {{ {g} }}"),
            k_main,
            12,
            vec![k_moved.into(), g_moved.into()],
        ),
        // The name comes in through a read-only `using enum`, or an alias.
        (
            "read-only-enum",
            third("namespace legacy { using enum third::E; }"),
            own(""),
            a_main,
            12,
            vec![a_moved.into(), "namespace acme {  inline int g() { return 5; } }".into()],
        ),
        (
            "read-only-enum-own-using",
            third("namespace legacy { using enum third::E; }"),
            own("using third::E::a;"),
            a_main,
            12,
            vec![a_moved.into(), kept("using third::E::a;")],
        ),
        (
            "alias",
            third("namespace legacy { namespace n = third; }"),
            own(""),
            "#define K() legacy::n::k\nint main() { return K()(1) + legacy::g(); }",
            12,
            vec![k_moved.into(), "namespace acme {  inline int g() { return 5; } }".into()],
        ),
        (
            "alias-both",
            third("namespace legacy { namespace n = third; }"),
            own("namespace n = third;"),
            "#define K() legacy::n::k\nint main() { return K()(1) + legacy::g(); }",
            12,
            vec![k_moved.into(), kept("namespace n = third;")],
        ),
    ];
    for (form, dep, own, main, result, lines) in &forms {
        for standard in ["c++20", "c++23"] {
            let tag = format!("names-owned-{form}-{standard}");
            let ran = names_run(&tag, (ORDINARY, standard), "", (dep, own, main), *result);
            let mut all = vec![OTHER_MOVED];
            all.extend(lines.iter().map(String::as_str));
            ran.publishes(&tag, &all);
        }
    }
    // The owned file defines the macro, the read-only one invokes it: no pin.
    let dep = third("namespace legacy { U }");
    let overload = "inline int k(char) { return 9; }";
    for (form, arg, result, own, lines) in [
        (
            "alone",
            "(1)",
            12,
            own(""),
            "namespace acme {  inline int g() { return 5; } }".to_owned(),
        ),
        ("overload", "('x')", 14, own(overload), kept(overload)),
    ] {
        for standard in ["c++20", "c++23"] {
            let tag = format!("names-owned-own-macro-{form}-{standard}");
            let main = k_main.replace("(1)", arg);
            let program = (dep.as_str(), own.as_str(), main.as_str());
            let macro_u = "#define U using third::k;";
            let ran = names_run(&tag, (ORDINARY, standard), macro_u, program, result);
            ran.publishes(&tag, &[OTHER_MOVED, &k_moved.replace("(1)", arg), &lines]);
        }
    }
}

/// C linkage, declared read-only in the root and defined in an owned header. That is one
/// function of the dependency (S1, `spec/landed/migrate/WP-622.md`): the owned definition
/// stays with the declaration, in both modes, and everything beside it moves. Moving it
/// gave the right value here too, but not where a constant expression calls it.
#[test]
fn wp625_a_c_linkage_function_a_read_only_file_declares_stays() {
    let dep = "namespace legacy { extern \"C\" int f(int); }";
    let own = "namespace legacy { extern \"C\" inline int f(int) { return 2; } \
               inline int g() { return 5; } }";
    let own_moved = "namespace acme { } namespace legacy { extern \"C\" inline int f(int) \
                     { return 2; } } namespace acme { inline int g() { return 5; } }";
    for (mode, options) in [("ordinary", ORDINARY), ("ladders", LADDERS)] {
        for standard in ["c++20", "c++23"] {
            let tag = format!("names-c-defined-{mode}-{standard}");
            let ran = names_run(&tag, (options, standard), "", (dep, own, MAIN), 7);
            ran.publishes(&tag, &[OTHER_MOVED, MAIN_MOVED, own_moved]);
        }
    }
}

/// Wrong images under the rule of the right run: the owned declaration that the refused
/// name needs moves as if it had no pin. The name then finds the read-only overload, or
/// nothing, and a row names what changed.
#[test]
fn wp625_an_image_that_moves_what_the_name_needs_is_refused() {
    let nested = "namespace legacy::in { inline int f(long) { return 1; } }\n\
                  namespace legacy { using in::f; }";
    let inner = "namespace legacy::in { inline int f(int) { return 2; } }";
    let inner_wrong = ("own0.h", "namespace legacy::in", "namespace acme::in");
    let g = "namespace legacy { inline int g() { return 3; } }";
    let shadow = "removed legacy::<shadow legacy::in::f(int)>";
    let tests: [Inner<'_>; 4] = [
        (
            "overload",
            "",
            (USING, OWN, MAIN),
            7,
            &[(
                "own.h",
                OWN_KEPT,
                "namespace acme { inline int f(int) { return 2; } inline int g() { return 5; } }",
            )],
            &["changed main()", "stale acme::f(int)"],
        ),
        (
            "nested-comment",
            inner,
            (nested, g, "int main() { return legacy::/*c*/f(1) + legacy::g(); }"),
            5,
            &[inner_wrong],
            &["changed main()", shadow, "stale acme::in::f(int)"],
        ),
        (
            "nested-macro",
            inner,
            (
                nested,
                "namespace legacy { inline int f(char) { return 3; } }",
                "#define F() legacy::f\nint main() { return F()(1); }",
            ),
            2,
            &[inner_wrong],
            &["not_parsed"],
        ),
        (
            "nested-enumerator",
            "namespace legacy { enum class E { a = 2 }; }",
            (
                "namespace legacy { using E::a; }",
                g,
                "int main() { return static_cast<int>(legacy::/*c*/a) + legacy::g(); }",
            ),
            5,
            &[("own0.h", "namespace legacy", "namespace acme")],
            &["not_parsed"],
        ),
    ];
    let (mut found, mut expected) = (Vec::new(), Vec::new());
    for (form, inner, program, result, edits, rows) in tests {
        for standard in ["c++20", "c++23"] {
            let tag = format!("names-wrong-{form}-{standard}");
            let ran = names_run(&tag, (ORDINARY, standard), inner, program, result);
            wp343_verified(&tag, &ran.report, &ran.patch);
            found.push((tag.clone(), reported_in(&tag, &ran, edits)));
            expected.push((tag, rows.iter().map(|row| (*row).to_owned()).collect::<Vec<_>>()));
        }
    }
    assert_eq!(found, expected);
}

/// Wrong images of three programs whose verdict this rule changed: what stays moves, or
/// the repeated using-declaration stays. Each keeps its value and is refused by the
/// stale rows of the names on the wrong side.
#[test]
fn wp625_the_wrong_side_in_a_program_that_publishes_now_is_refused() {
    let no_pin = "namespace legacy { enum class E { a = 4 }; using enum E; int k() { return 0; } }\n\
                  namespace other { using legacy::a; }\nint g();\n\
                  int main() { return static_cast<int>(other::a) + legacy::k() + g(); }";
    let k2 = "namespace legacy { int k2() { return 0; } }\nint g() { return legacy::k2(); }";
    let using = format!("{THIRD}namespace legacy {{ using third::k; }}");
    let repeated = "#include \"dep/dep.h\"\nnamespace legacy { using third::k; }\n// apart\n// apart\n\
                    namespace legacy { inline int through() { return k(7); } }\n\
                    int b() { return legacy::through(); }";
    let k_main = "#include \"dep/dep.h\"\n#define K() legacy::k\nint b();\n\
                  int main() { return K()(7) + b(); }";
    let enumerator = format!("{THIRD}namespace legacy {{ using enum third::E; }}");
    let own = "#include \"dep/dep.h\"\nnamespace legacy { using enum third::E; }";
    let a_main = "#include \"own.h\"\n#define A() legacy::a\nint g();\n\
                  int main() { return static_cast<int>(A()) + g(); }";
    let programs: [Wrong<'_>; 3] = [
        (
            "no-pin",
            &[("m.cpp", no_pin), ("b.cpp", k2)],
            4,
            &[
                (
                    "m.cpp",
                    "using enum E;",
                    "} namespace acme { using enum legacy::E; } namespace legacy {",
                ),
                ("m.cpp", "using legacy::a", "using acme::a"),
            ],
            &["stale acme::E", "stale acme::a"],
        ),
        (
            "repeated",
            &[("dep/dep.h", &using), ("m.cpp", k_main), ("b.cpp", repeated)],
            14,
            &[
                (
                    "b.cpp",
                    "namespace acme { using third::k; }",
                    "namespace legacy { using third::k; }",
                ),
                ("b.cpp", "return k(7)", "return legacy::k(7)"),
            ],
            &["stale legacy::k"; 3],
        ),
        (
            "enumerator",
            &[("dep/dep.h", &enumerator), ("own.h", own), ("m.cpp", a_main), ("b.cpp", k2)],
            7,
            &[("own.h", "namespace legacy {", "namespace acme {")],
            &["stale acme::a", "stale acme::E"],
        ),
    ];
    let (mut found, mut expected) = (Vec::new(), Vec::new());
    for (form, files, result, edits, rows) in programs {
        for standard in ["c++20", "c++23"] {
            let tag = format!("names-side-{form}-{standard}");
            let ran = files_run(&tag, (ORDINARY, standard), files, result);
            wp343_verified(&tag, &ran.report, &ran.patch);
            found.push((tag.clone(), reported_in(&tag, &ran, edits)));
            expected.push((tag, rows.iter().map(|row| (*row).to_owned()).collect::<Vec<_>>()));
        }
    }
    assert_eq!(found, expected);
}

/// A refused name with no pin but a read-only using-declaration or alias has none, and the
/// round says that what it names stays. A run ended with `unit_unknown` before: it now ends
/// with a verdict, and publishes nothing, as if the header defined the class itself.
#[test]
fn wp625_a_read_only_name_as_the_only_pin_leaves_none() {
    let class = "struct B { static constexpr int k() { return 4; } };";
    let own = "#include \"dep/dep.h\"\n\
         namespace legacy { static_assert([] { return DEPK(); }() == 4); }\n\
         namespace legacy { int one() { return 1; } int two() { return 3; } }\n\
         int main() { return legacy::one() + legacy::two(); }";
    for (form, declared, name) in [
        ("class", format!("namespace legacy {{ {class} }}"), "B"),
        (
            "using",
            format!("namespace third {{ {class} }}\nnamespace legacy {{ using third::B; }}"),
            "B",
        ),
        (
            "alias",
            format!("namespace third {{ {class} }}\nnamespace legacy {{ namespace al = third; }}"),
            "al::B",
        ),
    ] {
        let dep = format!("{declared}\n#define DEPK() {name}::k()");
        for standard in ["c++20", "c++23"] {
            let tag = format!("names-only-pin-{form}-{standard}");
            let files = [("dep/dep.h", dep.as_str()), ("a.cpp", own), ("b.cpp", OTHER)];
            let ran = files_run(&tag, (ORDINARY, standard), &files, 4);
            assert_eq!(get_str(&ran.summary, "stop_reason"), Some("verify_rejected"), "{tag}");
            assert!(ran.added().is_empty(), "{tag}");
            let causes = wp378_namespace_pin::wp378_none_causes(&ran.summary, 1);
            assert_eq!(causes, (None, Some(1)), "{tag}: {:?}", ran.summary);
        }
    }
}

/// A global alias of a read-only alias for the root, or for a namespace in it, is an edit
/// the requalifier cannot make, so its file stays with the overload it calls. The file
/// asked for the read-only alias too, which nothing can keep, and the ordinary run ended
/// with `unit_unknown`. The rest moves now.
/// Where the overload moves all the same, the call finds the read-only one.
#[test]
fn wp625_an_alias_of_a_read_only_alias_does_not_stop_the_run() {
    let k = "inline int k(int) { return 4; }";
    let other =
        "namespace legacy { inline int z() { return 0; } }\nint y() { return legacy::z(); }";
    let moved =
        ["namespace acme { inline int z() { return 0; } }", "int y() { return acme::z(); }"];
    for (form, space, target) in [("root", "legacy", "::legacy"), ("nested", "legacy::in", "in")] {
        let dep = format!(
            "namespace {space} {{ inline int k(long) {{ return 6; }} }}\n\
             namespace legacy {{ namespace n = {target}; }}"
        );
        let own = format!(
            "#include \"dep/dep.h\"\nnamespace {space} {{ {k} }}\nnamespace legacy {{ int g(); }}"
        );
        let inner = ("own.h", format!("namespace {space} {{ {k} }}"));
        let wrong = format!("namespace {} {{ {k} }}", space.replace("legacy", "acme"));
        for (how, alias) in [
            ("comment", "namespace m = legacy::/*c*/n;"),
            ("macro", "#define N() legacy::n\nnamespace m = N();"),
        ] {
            let main = format!(
                "#include \"own.h\"\n{alias}\nint use() {{ return m::k(1); }}\n\
                 int main() {{ return use() * 10 + legacy::g(); }}"
            );
            let files = [
                ("dep/dep.h", dep.as_str()),
                ("own.h", &own),
                ("m.cpp", &main),
                ("b.cpp", "#include \"own.h\"\nnamespace legacy { int g() { return 2; } }"),
                ("c.cpp", other),
            ];
            for (options, mode) in [(ORDINARY, "ordinary"), (LADDERS, "ladders")] {
                for standard in ["c++20", "c++23"] {
                    let tag = format!("names-global-alias-{form}-{how}-{mode}-{standard}");
                    let ran = files_run(&tag, (options, standard), &files, 42);
                    ran.publishes(&tag, &moved);
                    assert_eq!(ran.frozen(), 1, "{tag}: {:?}", ran.summary);
                    let edit = [(inner.0, inner.1.as_str(), wrong.as_str())];
                    let found = reported_in(&tag, &ran, &edit);
                    let row = "changed use()".to_owned();
                    assert!(found.contains(&row), "{tag}: {found:?}");
                }
            }
        }
    }
}

/// The run of `files`, given without the guard of a header and the last line end. The
/// program returns `result` before and after.
fn files_run(tag: &str, run: (&[&str], &str), files: &[(&str, &str)], result: i32) -> Ran {
    let texts = whole(files);
    let files: Vec<_> = files.iter().zip(&texts).map(|(f, text)| (f.0, text.as_str())).collect();
    ran(tag, run, &files, "", result)
}

fn whole(files: &[(&str, &str)]) -> Vec<String> {
    let guard = |path: &str| {
        if Path::new(path).extension().is_some_and(|e| e == "h") { "#pragma once\n" } else { "" }
    };
    files.iter().map(|(path, text)| format!("{}{text}\n", guard(path))).collect()
}

const OWN_LINES: &str = "#include \"dep/dep.h\"\nnamespace legacy {\nint o();\n\
     inline int f(int) { return 2; }\n}";
/// The lines of `m.cpp` and `own.h` that change where `f(int)` alone stays.
const F_KEPT: [&str; 2] =
    ["namespace acme {", "} namespace legacy { inline int f(int) { return 2; } } namespace acme {"];
const CALLS_ONE: &str = "#include \"own.h\"\n#define F() legacy::f\n\
     int main() { return F()(1) * 10 + legacy::o(); }";
const CALLS_BOTH: &str = "#include \"own.h\"\n#define F() legacy::f\n\
     int main() { return (F()(1) + F()(1L)) * 10 + legacy::o(); }";
const ONE_MOVED: &str = "int main() { return F()(1) * 10 + acme::o(); }";
const BOTH_MOVED: &str = "int main() { return (F()(1) + F()(1L)) * 10 + acme::o(); }";

/// The rule is per translation unit: an owned using-declaration that only another file
/// writes is a declaration of its own there. `m.cpp` leaves it no pin, and it moves with
/// its reader. The other file's one names the same entity, one overload more, or another
/// entity, or it stands beside the entity's definition, a nested one or a specialization.
/// In ladders the reader of the name is frozen, and the rule is not asked.
#[test]
#[allow(clippy::too_many_lines)]
fn wp625_a_using_declaration_of_another_file_moves() {
    let own = OWN_LINES;
    let to_in = "namespace legacy::in { int f(long); }\nnamespace legacy { using in::f; }";
    let defined = "namespace other { int f(long); }\nnamespace legacy { using other::f; }";
    let specialized = "namespace other {\ntemplate <class T> int f(T);\n\
         template <> int f(long);\n}\nnamespace legacy { using other::f; }";
    let forms: [Form<'_>; 7] = [
        (
            "same",
            &[
                ("dep/dep.h", USING),
                ("own.h", own),
                ("m.cpp", CALLS_ONE),
                (
                    "b.cpp",
                    "#include \"own.h\"\nnamespace legacy {\nusing other::f;\n\
                     int o() { return f(1L); }\n}",
                ),
            ],
            21,
            &["namespace acme {", ONE_MOVED],
        ),
        (
            "header",
            &[
                ("dep/dep.h", USING),
                ("own.h", own),
                ("m.cpp", CALLS_ONE),
                ("b.h", "#include \"own.h\"\nnamespace legacy { using other::f; }"),
                ("b.cpp", "#include \"b.h\"\nnamespace legacy { int o() { return f(1L); } }"),
            ],
            21,
            &[
                "namespace acme { int o() { return f(1L); } }",
                "namespace acme { using other::f; }",
                ONE_MOVED,
            ],
        ),
        (
            "more",
            &[
                ("dep/dep.h", USING),
                ("own.h", own),
                ("m.cpp", CALLS_ONE),
                (
                    "b.cpp",
                    "#include \"own.h\"\nnamespace other { inline int f(double) { return 3; } }\n\
                     namespace legacy {\nusing other::f;\n\
                     int o() { return f(1.5) + f(1L); }\n}",
                ),
            ],
            24,
            &["namespace acme {", ONE_MOVED],
        ),
        (
            "other",
            &[
                ("dep/dep.h", USING),
                ("own.h", "namespace legacy {\nint o();\ninline int f(int) { return 2; }\n}"),
                (
                    "m.cpp",
                    "#include \"dep/dep.h\"\n#include \"own.h\"\n#define F() legacy::f\n\
                     int main() { return F()(1) * 10 + legacy::o(); }",
                ),
                (
                    "b.cpp",
                    "#include \"own.h\"\nnamespace fifth { inline int f(long) { return 6; } }\n\
                     namespace legacy {\nusing fifth::f;\nint o() { return f(1L); }\n}",
                ),
            ],
            26,
            &["namespace acme {", ONE_MOVED],
        ),
        (
            "defined",
            &[
                ("dep/dep.h", defined),
                ("own.h", own),
                ("m.cpp", CALLS_BOTH),
                (
                    "b.cpp",
                    "#include \"own.h\"\nnamespace other { int f(long) { return 1; } }\n\
                     namespace legacy {\nusing other::f;\nint o() { return f(1L); }\n}",
                ),
            ],
            31,
            &["namespace acme {", BOTH_MOVED],
        ),
        (
            "nested",
            &[
                ("dep/dep.h", to_in),
                ("own.h", own),
                ("m.cpp", CALLS_BOTH),
                (
                    "b.cpp",
                    "#include \"own.h\"\nnamespace legacy::in { int f(long) { return 1; } }\n\
                     namespace legacy {\nusing in::f;\nint o() { return f(1L); }\n}",
                ),
            ],
            31,
            &["namespace acme {", "using ::legacy::in::f;", BOTH_MOVED],
        ),
        (
            "specialized",
            &[
                ("dep/dep.h", specialized),
                ("own.h", own),
                ("m.cpp", CALLS_BOTH),
                (
                    "b.cpp",
                    "#include \"own.h\"\nnamespace other { template <> int f(long) { return 1; } }\n\
                     namespace legacy {\nusing other::f;\nint o() { return f(1L); }\n}",
                ),
            ],
            31,
            &["namespace acme {", BOTH_MOVED],
        ),
    ];
    for (form, files, result, moved) in forms {
        for standard in ["c++20", "c++23"] {
            let tag = format!("names-across-{form}-{standard}");
            let ran = files_run(&tag, (ORDINARY, standard), files, result);
            let lines: Vec<&str> = moved.iter().chain(&F_KEPT).copied().collect();
            ran.publishes(&tag, &lines);
            let tag = format!("names-across-{form}-ladders-{standard}");
            let ran = files_run(&tag, (LADDERS, standard), files, result);
            assert_eq!(ran.frozen(), 1, "{tag}: {:?}", ran.summary);
            let moved =
                if form == "header" { &["namespace acme { using other::f; }"][..] } else { &[] };
            assert_eq!(ran.added(), moved, "{tag}");
        }
    }
}

/// A namespace alias, as the using-declaration above: `b.cpp` has its own alias of the
/// name, to the same namespace or to another one, and it moves. `m.cpp`'s refused name
/// pins the function that writes it.
#[test]
fn wp625_a_namespace_alias_of_another_file_moves() {
    let spaces = "namespace third { inline int k(int) { return 7; } }\n\
                  namespace fourth { inline int k(int) { return 8; } }";
    let alias = "#include \"ns.h\"\nnamespace legacy { namespace n = third; }";
    for (how, call, macro_line) in
        [("macro", "K()(1)", "\n#define K() n::k"), ("comment", "n/*c*/::k(1)", "")]
    {
        let dep = format!("{alias}{macro_line}");
        let main = format!(
            "#include \"dep/dep.h\"\n#include \"own.h\"\n\
             namespace legacy {{ int h() {{ return {call}; }} }}\n\
             int main() {{ return legacy::h() * 10 + legacy::o(); }}"
        );
        for (which, target, result) in [("same", "third", 77), ("other", "fourth", 78)] {
            let b = format!(
                "#include \"dep/ns.h\"\n#include \"own.h\"\nnamespace legacy {{\n\
                 namespace n = {target};\nint o() {{ return n::k(1); }}\n}}"
            );
            let files = [
                ("dep/ns.h", spaces),
                ("dep/dep.h", &dep),
                ("own.h", "namespace legacy { int o(); }"),
                ("m.cpp", &main),
                ("b.cpp", &b),
            ];
            let kept = format!(
                "namespace acme {{ }} namespace legacy {{  int h() {{ return {call}; }} }} \
                 namespace acme {{  }}"
            );
            let main_moved = "int main() { return legacy::h() * 10 + acme::o(); }";
            let own_moved = "namespace acme { int o(); }";
            for standard in ["c++20", "c++23"] {
                let tag = format!("names-alias-{how}-{which}-{standard}");
                let ran = files_run(&tag, (ORDINARY, standard), &files, result);
                ran.publishes(&tag, &["namespace acme {", main_moved, own_moved]);
                let tag = format!("names-alias-{how}-{which}-ladders-{standard}");
                let ran = files_run(&tag, (LADDERS, standard), &files, result);
                if how == "comment" {
                    ran.publishes(&tag, &["namespace acme {", &kept, main_moved, own_moved]);
                } else {
                    assert_eq!((ran.frozen(), ran.added().len()), (1, 0), "{tag}");
                }
            }
        }
    }
}

/// An entity with C++ linkage that a read-only file declares and `b.cpp` defines stays by
/// S1 in every file, so the rule is not asked for it: a function, a variable, a class and
/// a specialization. `m.cpp` names it through a refused name.
#[test]
fn wp625_a_definition_in_another_file_stays_by_ownership() {
    let hidden = "namespace legacy { int o(); }";
    let own_hidden = format!("#include \"dep/dep.h\"\n{hidden}");
    let o_moved = "namespace acme { int o(); }";
    let f_defined = "namespace legacy { int o() { return f(1L); } }";
    let f_moved = "namespace acme { int o() { return ::legacy::f(1L); } }";
    let function = format!(
        "#include \"own.h\"\nnamespace legacy {{ int f(long) {{ return 1; }} }}\n{f_defined}"
    );
    let special = format!(
        "#include \"own.h\"\nnamespace legacy {{ template <> int f(long) {{ return 1; }} }}\n{f_defined}"
    );
    let forms: [Form<'_>; 4] = [
        (
            "function",
            &[
                ("dep/dep.h", "namespace legacy { int f(long); }"),
                ("own.h", OWN_LINES),
                ("m.cpp", CALLS_BOTH),
                ("b.cpp", &function),
            ],
            31,
            &[f_moved, BOTH_MOVED, F_KEPT[0], F_KEPT[1]],
        ),
        (
            "specialization",
            &[
                (
                    "dep/dep.h",
                    "namespace legacy {\ntemplate <class T> int f(T);\ntemplate <> int f(long);\n}",
                ),
                ("own.h", OWN_LINES),
                ("m.cpp", CALLS_BOTH),
                ("b.cpp", &special),
            ],
            31,
            &[f_moved, BOTH_MOVED, F_KEPT[0], F_KEPT[1]],
        ),
        (
            "variable",
            &[
                ("dep/dep.h", "namespace legacy { extern int v; }\n#define V() v"),
                ("own.h", &own_hidden),
                (
                    "m.cpp",
                    "#include \"own.h\"\nnamespace legacy { int h() { return V(); } }\n\
                     int main() { return legacy::h() * 10 + legacy::o(); }",
                ),
                (
                    "b.cpp",
                    "#include \"own.h\"\nnamespace legacy { int v = 4; }\n\
                     namespace legacy { int o() { return v; } }",
                ),
            ],
            44,
            &[
                "namespace acme { int o() { return ::legacy::v; } }",
                "int main() { return legacy::h() * 10 + acme::o(); }",
                o_moved,
            ],
        ),
        (
            "class",
            &[
                ("dep/dep.h", "namespace legacy { struct S; }\n#define S_() S"),
                ("own.h", "#include \"dep/dep.h\"\nnamespace legacy { S* make(); }"),
                (
                    "m.cpp",
                    "#include \"own.h\"\nnamespace legacy { int take(S*); }\n\
                     namespace legacy { int h() { S_()* s = make(); return take(s); } }\n\
                     int main() { return legacy::h(); }",
                ),
                (
                    "b.cpp",
                    "#include \"own.h\"\nnamespace legacy { struct S { int v; }; }\n\
                     namespace legacy { int take(S* s) { return s->v; } }\n\
                     namespace legacy { S* make() { static S s{4}; return &s; } }",
                ),
            ],
            4,
            &[],
        ),
    ];
    for (form, files, result, lines) in forms {
        for standard in ["c++20", "c++23"] {
            let tag = format!("names-ownership-{form}-{standard}");
            let ran = files_run(&tag, (ORDINARY, standard), files, result);
            if form == "class" {
                assert!(!ran.patch.contains("+namespace acme { struct S"), "{tag}: {}", ran.patch);
                wp343_verified(&tag, &ran.report, &ran.patch);
            } else {
                ran.publishes(&tag, lines);
            }
        }
    }
}

/// `b.cpp`, whose C-linkage `hv` a template of the read-only header finds. With `hv` in
/// `acme` GCC gives another value or does not link.
const PICKS: &str = "template <class T, int V = legacy::look(T{3})> int pick(int) { return 1; }\n\
     template <class T> int pick(...) { return 2; }\n\
     namespace legacy { int o() { return pick<int>(0); } }";
const ARRAY: &str = "namespace legacy { int o() { return sizeof(char[look(4)]); } }";
const OVERLOAD: &str = "namespace legacy { inline int hv(const char*) { return 3; } }";
const OWN_HV: &str = "#include \"dep/dep.h\"\nnamespace legacy { int o(); }";

/// A function with C linkage has no ownership row in a read-only file either, but it is one
/// entity in the whole program. `m.cpp`, whose owned overload stands beside it, declares it
/// in the read-only header alone, and `b.cpp` defines it. The definition stays: had it
/// moved, GCC would give another value (72 for 71, 32 for 31) or not link.
#[test]
fn wp625_a_c_linkage_definition_in_another_file_stays() {
    let dep = "namespace legacy { extern \"C\" constexpr int hv(int); }\n\
               namespace legacy { template <class T> constexpr int look(T t) { return hv(t); } }";
    let hv = "namespace legacy { extern \"C\" constexpr int hv(int a) { return a; } }";
    let o_own = "namespace acme { int o(); }";
    let pick_moved = "namespace acme { int o() { return pick<int>(0); } }";
    let array_moved = "namespace acme { int o() { return sizeof(char[::legacy::look(4)]); } }";
    let sized = "LV()(\"a\") + int(sizeof(LV()(1)))";
    for (form, call, reads, result, b_moved) in [
        ("pick", sized, PICKS, 71, pick_moved),
        ("pick-called", "LV()(\"a\") + 0", PICKS, 31, pick_moved),
        ("array", sized, ARRAY, 74, array_moved),
    ] {
        let main = format!(
            "#include \"own.h\"\n#define LV() legacy::hv\n{OVERLOAD}\n\
             int main() {{ return ({call}) * 10 + legacy::o(); }}"
        );
        let b = format!("#include \"own.h\"\n{hv}\n{reads}");
        let files = [("dep/dep.h", dep), ("own.h", OWN_HV), ("m.cpp", &main), ("b.cpp", &b)];
        let main_moved = format!("int main() {{ return ({call}) * 10 + acme::o(); }}");
        for standard in ["c++20", "c++23"] {
            let tag = format!("names-c-{form}-{standard}");
            let ran = files_run(&tag, (ORDINARY, standard), &files, result);
            assert_eq!(ran.added(), [b_moved, main_moved.as_str(), o_own], "{tag}");
        }
    }
}

/// The rule holds for a using-declaration of a C-linkage function too, whose definition is
/// in `b.cpp`. The definition stays by S1 (WP-622): had it moved, GCC would give 72 for 71
/// and 82 for 81. The read-only C-linkage function itself is no pin either. With ladders
/// three of the forms publish nothing. Without that rule this test fails because the first
/// run stops, not by a value.
#[test]
fn wp625_a_refused_using_declaration_of_a_c_linkage_function_is_no_pin() {
    let look =
        "namespace legacy { template <class T> constexpr int look(T t) { return in::hv(t); } }";
    let target = "namespace legacy::in { extern \"C\" constexpr int hv(int); }";
    let hv = "namespace legacy::in { extern \"C\" constexpr int hv(int a) { return a; } }";
    let using = format!("{target}\nnamespace legacy {{ using in::hv; }}\n{look}");
    let through_alias = format!(
        "{target}\nnamespace legacy {{ namespace al = in; }}\nnamespace legacy {{ using al::hv; }}\n{look}"
    );
    let mixed = format!(
        "{target}\nnamespace legacy::in {{ inline int hv(long, long) {{ return 1; }} }}\n\
         namespace legacy {{ using in::hv; }}\n{look}"
    );
    let main = |overload: &str, call: &str| {
        format!(
            "#include \"own.h\"\n#define LV() legacy::hv\n{overload}\n\
             int main() {{ return ({call}) * 10 + legacy::o(); }}"
        )
    };
    let sized = "LV()(\"a\") + int(sizeof(LV()(1)))";
    let in_main = main(OVERLOAD, sized);
    let in_header = main("", sized);
    let of_mixed = main(OVERLOAD, "LV()(\"a\") + LV()(1L, 1L) + int(sizeof(LV()(1)))");
    let own_with = format!("{OWN_HV}\n{OVERLOAD}");
    let b = format!("#include \"own.h\"\n{hv}\n{PICKS}");
    let function = "namespace legacy { extern \"C\" inline int f(long) { return 1; } }";
    let own_f = format!("#include \"dep/dep.h\"\n{OWN}");
    let main_f = format!("#include \"own.h\"\n{MAIN}");
    let of_function =
        [("dep/dep.h", function), ("own.h", &own_f), ("m.cpp", &main_f), ("b.cpp", OTHER)];
    for (mode, options, lines) in [
        ("ordinary", ORDINARY, &[OTHER_MOVED, MAIN_MOVED, OWN_KEPT][..]),
        ("ladders", LADDERS, &[OTHER_MOVED]),
    ] {
        for standard in ["c++20", "c++23"] {
            let tag = format!("names-c-using-function-{mode}-{standard}");
            files_run(&tag, (options, standard), &of_function, 7).publishes(&tag, lines);
        }
    }
    let using_lines = [
        "namespace acme { int o() { return pick<int>(0); } }",
        "int main() { return (LV()(\"a\") + int(sizeof(LV()(1)))) * 10 + acme::o(); }",
        "namespace acme { int o(); }",
    ];
    let mixed_lines = [
        "namespace acme { int o() { return pick<int>(0); } }",
        "int main() { return (LV()(\"a\") + LV()(1L, 1L) + int(sizeof(LV()(1)))) * 10 + acme::o(); }",
        "namespace acme { int o(); }",
    ];
    let forms: [Form<'_>; 4] = [
        (
            "target",
            &[("dep/dep.h", &using), ("own.h", OWN_HV), ("m.cpp", &in_main), ("b.cpp", &b)],
            71,
            &using_lines,
        ),
        (
            "target-header",
            &[("dep/dep.h", &using), ("own.h", &own_with), ("m.cpp", &in_header), ("b.cpp", &b)],
            71,
            &using_lines,
        ),
        (
            "target-alias",
            &[("dep/dep.h", &through_alias), ("own.h", OWN_HV), ("m.cpp", &in_main), ("b.cpp", &b)],
            71,
            &using_lines,
        ),
        (
            "target-mixed",
            &[("dep/dep.h", &mixed), ("own.h", OWN_HV), ("m.cpp", &of_mixed), ("b.cpp", &b)],
            81,
            &mixed_lines,
        ),
    ];
    for (form, given, result, lines) in forms {
        let texts = whole(given);
        let files: Vec<_> =
            given.iter().zip(&texts).map(|(f, text)| (f.0, text.as_str())).collect();
        for standard in ["c++20", "c++23"] {
            let tag = format!("names-c-using-{form}-{standard}");
            ran(&tag, (ORDINARY, standard), &files, "", result).publishes(&tag, lines);
            let tag = format!("{tag}-ladders");
            let ran = ran(&tag, (LADDERS, standard), &files, "", result);
            if form != "target-mixed" {
                assert_eq!(get_str(&ran.summary, "stop_reason"), Some("base_verified"), "{tag}");
                assert!(ran.added().is_empty(), "{tag}");
            } else {
                ran.publishes(&tag, lines);
            }
        }
    }
}
