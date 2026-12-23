//! A part that the digest has no form for rejects its reader (WP-617,
//! `spec/verify.md` §4 step 3 "Part not written", `spec/migrate.md` §8).
//!
//! The digests of the unit are equal, because the part is in neither. In each
//! wrong image here nothing else that verify reports is a change. More pairs
//! are `derived_rows/not_written.txt` and `lost_not_written.txt`.

use super::wp609_gate::{MODES, counts, gnu_exit, migrate_and, migrate_at};
use super::wp617_order::{compare, database, moved};
use super::*;

/// The one name of `<meta>` that the programs need, without the header.
const INFO: &str = "namespace std { namespace meta { using info = decltype(^^int); } }\n";
/// A static for each specialisation.
const STATIC: &str = "template <std::meta::info E> int id = 0;\n";
const TAG: &str = "template <std::meta::info E> struct Tag {\n\
    static int *id() { static int n; return &n; } };\n";
const SAME_TAG: &str = "int *outer() { return Tag<^^dep>::id(); }\n\
    namespace legacy { int h() { return Tag<^^dep>::id() == ::outer() ? 7 : 50; } }\n";
/// Programs in which a reflection is only a template argument, and which ask
/// what specialisation it makes: the kind of entity reflected, or how the
/// program asks. Each has its name, what the header declares at namespace
/// scope and in the destination, the template, and the rest, whose `legacy::h`
/// returns 7 while both sides reflect one entity.
const REFLECTED: [(&str, &str, &str, &str); 13] = [
    ("function", "inline int dep() { return 1; }", TAG, SAME_TAG),
    ("variable", "inline int dep = 1;", TAG, SAME_TAG),
    ("enumerator", "enum { dep = 1 };", TAG, SAME_TAG),
    ("template", "template <class T> struct dep {};", TAG, SAME_TAG),
    ("namespace", "namespace dep {}", TAG, SAME_TAG),
    ("concept", "template <class T> concept dep = true;", TAG, SAME_TAG),
    ("class", "struct dep {};", TAG, SAME_TAG),
    (
        "member",
        "struct S { int a; };",
        TAG,
        "int *outer() { return Tag<^^S::a>::id(); }\n\
         namespace legacy { int h() { return Tag<^^S::a>::id() == ::outer() ? 7 : 50; } }\n",
    ),
    (
        "registry",
        "void on_open();",
        "template <std::meta::info E> int hits = 0;\n",
        "inline int read_open() { return hits<^^on_open> == 1 ? 7 : 50; }\n\
         namespace legacy { int h() { hits<^^on_open>++; return ::read_open(); } }\n",
    ),
    (
        "address",
        "struct dep {};",
        STATIC,
        "int *outer() { return &id<^^dep>; }\n\
         namespace legacy { int h() { return &id<^^dep> == ::outer() ? 7 : 50; } }\n",
    ),
    (
        "function-static",
        "struct dep {};",
        "template <std::meta::info E> int &id() { static int n; return n; }\n",
        "int *outer() { return &id<^^dep>(); }\n\
         namespace legacy { int h() { return &id<^^dep>() == ::outer() ? 7 : 50; } }\n",
    ),
    (
        "typeid",
        "struct dep {};",
        "#include <typeinfo>\ntemplate <std::meta::info E> struct Tag {};\n",
        "const std::type_info &outer() { return typeid(Tag<^^dep>); }\n\
         namespace legacy { int h() { return typeid(Tag<^^dep>) == ::outer() ? 7 : 50; } }\n",
    ),
    (
        "handler",
        "struct dep {};",
        "template <std::meta::info E> struct Tag {};\n",
        "void outer() { throw Tag<^^dep>{}; }\n\
         namespace legacy { int h() { try { ::outer(); } catch (Tag<^^dep> &) { return 7; }\n\
         catch (...) {} return 50; } }\n",
    ),
];
/// Only GCC 16 can run the programs with a reflection.
const NOT_RUN: i32 = -1;
const REFLECTION: [&str; 2] = ["-std=c++26", "-freflection"];

/// The digest has a reflection neither by entity nor by name, so nothing that
/// is recorded differs, and it says so: it has no form for the part. Both modes
/// refuse the images, which return 50 for 7. With the entity of the destination
/// away the images are right, 7, and are lost as well: they move when the
/// digest writes what a reflection names. With site ladders the judge asks the
/// same question and keeps the one name.
#[test]
fn a_reflection_that_is_only_a_template_argument_is_refused() {
    for (name, declared, template, rest) in REFLECTED {
        for (dep, value) in [
            (format!("namespace acme {{ {declared} }}\n{declared}\n"), 50),
            (format!("{declared}\n"), 7),
        ] {
            let main = format!(
                "#include \"dep/d.h\"\n{INFO}{template}{rest}\
                 int main() {{ return legacy::h(); }}\n"
            );
            let root = test_root(&format!("wp617-reflected-{name}-{value}"));
            for (main, value) in [(&main, 7), (&main.replace("legacy", "acme"), value)] {
                let exit = gnu_exit("g++-16", &root, &REFLECTION, &dep, main);
                assert!([None, Some(value)].contains(&exit), "{main}: {exit:?}");
            }
            for (mode, options) in MODES {
                let tag = format!("reflected-{name}-{value}-{mode}");
                let end = migrate_and(&tag, "c++26", options, "", &dep, &main, |_, _| NOT_RUN);
                let at = format!("{tag}: {}\n{}", end.out, end.patch);
                assert_eq!(end.exits, (NOT_RUN, None), "{at}");
                if options.is_empty() {
                    let named = |(kind, n): &(String, u64)| kind == "part_not_written" && *n > 0;
                    assert!(end.rejected.iter().flatten().any(named), "{at} {:?}", end.rejected);
                } else {
                    assert_eq!(end.pinned, counts(&[("judge", 1)]), "{at}");
                }
            }
        }
    }
}

/// A reflection in a reader that the edit does not reach: its image does not
/// differ, no unit of it is compared, and the file that moves is published.
#[test]
fn a_reflection_in_a_reader_that_is_not_edited_keeps_nothing_back() {
    let (_, declared, template, _) = REFLECTED[9];
    let other = format!("{INFO}{declared}\n{template}int g() {{ return id<^^dep>; }}\n");
    let main = "namespace legacy { inline int f() { return 7; } }\nint g();\n\
        int main() { return legacy::f() + g(); }\n";
    for (mode, options) in MODES {
        let root = test_root(&format!("wp617-not-edited-{mode}"));
        let src = root.join("src");
        fs::create_dir_all(src.join("dep")).unwrap();
        fs::write(src.join("m.cpp"), main).unwrap();
        fs::write(src.join("other.cpp"), &other).unwrap();
        let files = ["m.cpp", "other.cpp"].map(|file| (file.to_owned(), REFLECTION[1]));
        let cdb = database(&src, "c++26", &files);
        let end = migrate_at(&root, mode, cdb, options, "", |_, _| NOT_RUN);
        let at = format!("{mode}: {}\n{}", end.out, end.patch);
        assert_eq!(end.exits, (NOT_RUN, Some(NOT_RUN)), "{at}");
        assert!(end.patch.contains("+namespace acme"), "{at}");
        assert!(!end.patch.contains("other.cpp"), "{at}");
        assert!(end.rejected.is_empty(), "{at}");
    }
}

/// `#pragma comment(lib, STR(NS))` names another library when the macro's body
/// moves: `<order>` has no form for the libraries, and its digests are equal.
/// Only an image written by hand has this today: the plan leaves the body of a
/// macro that is made a string alone.
#[test]
fn another_library_named_by_a_pragma_is_refused() {
    const MAIN: &str = "#define NS legacy\n#define STR_(x) #x\n#define STR(x) STR_(x)\n\
        #pragma comment(lib, STR(NS))\nextern \"C\" int v();\n\
        namespace NS { inline int f() { return v(); } }\nint main() { return legacy::f(); }\n";
    for standard in ["c++17", "c++23"] {
        let root = test_root(&format!("wp617-library-{standard}"));
        let (src, after) = (root.join("src"), root.join("after"));
        for (dir, text) in [(&src, MAIN.to_owned()), (&after, moved(MAIN))] {
            fs::create_dir_all(dir.join("dep")).unwrap();
            fs::write(dir.join("m.cpp"), text).unwrap();
        }
        // Two libraries, each a shared object with its own `v`.
        for (library, value) in [("legacy", 7), ("acme", 50)] {
            let source = root.join(format!("{library}.cpp"));
            fs::write(&source, format!("extern \"C\" int v() {{ return {value}; }}\n")).unwrap();
            let mut clang = oracle::oracle().link();
            clang.args(["-shared", "-fPIC", "-fuse-ld=lld"]).arg(source);
            let output = clang.arg("-o").arg(root.join(format!("lib{library}.so"))).output();
            let output = output.unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
        }
        for (dir, value) in [(&src, 7), (&after, 50)] {
            let executable = dir.join("program");
            let mut clang = oracle::oracle().link();
            clang.arg(format!("-std={standard}")).arg("-fuse-ld=lld").arg(dir.join("m.cpp"));
            clang.arg(format!("-L{}", root.display()));
            clang.arg(format!("-Wl,-rpath,{}", root.display()));
            let output = clang.arg("-o").arg(&executable).output().unwrap();
            assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
            let exit = proc::program(&executable).status().unwrap().code();
            assert_eq!(exit, Some(value), "{standard}");
        }
        let readers = compare(&root, standard, &[("m.cpp".to_owned(), "")]);
        let reader = &readers["m.cpp"];
        let [finding] = &reader.findings[..] else { panic!("{reader:?}") };
        assert_eq!(finding.name, "<order>", "{standard}");
        assert_eq!(finding.pre, finding.post, "{standard}: {reader:?}");
        let what = &finding.location.as_ref().unwrap().post.what;
        assert!(what.starts_with("unsupported Ast/dependent_libraries"), "{reader:?}");
        let kinds = [("indeterminate", 1), ("part_not_written", 1)];
        assert_eq!((&reader.kinds[..], reader.rejected), (&kinds[..], true), "{standard}");
    }
}

/// `Dep` in the closure of a base class is the global one, and the one of the
/// destination after the move: 50 for 7. The digest has no form for a closure
/// that a base class owns, and nothing that is recorded differs.
#[test]
fn a_closure_in_a_base_class_is_refused() {
    let dep = "#pragma once\nnamespace acme { struct Dep { char c[50]; }; }\n";
    let main = "#include \"dep/d.h\"\nstruct Dep { char c[7]; };\n\
        namespace legacy { struct B : decltype([] { return int(sizeof(Dep)); }) {};\n\
        inline int h() { return B()(); } }\nint main() { return legacy::h(); }\n";
    let (mode, options) = MODES[1];
    for standard in ["c++20", "c++23"] {
        let root = test_root(&format!("wp617-closure-base-gnu-{standard}"));
        for (main, value) in [(main, 7), (&main.replace("legacy", "acme"), 50)] {
            let option = format!("-std={standard}");
            let exit = gnu_exit("g++-14", &root, &[&option], dep, main);
            assert!([None, Some(value)].contains(&exit), "{main}: {exit:?}");
        }
        let tag = format!("closure-base-{mode}");
        let end = migrate_and(&tag, standard, options, "", dep, main, |_, _| 7);
        let at = format!("{tag} {standard}: {}\n{}", end.out, end.patch);
        assert_eq!(end.exits, (7, None), "{at}");
        assert_eq!(end.pinned, counts(&[("judge", 2)]), "{at}");
    }
}

/// After the move `h`'s constraint asks the destination's `hit`, whose
/// parameter completes `K<int>` and so deduces the type of `au<Later>` while
/// `Later` is incomplete: the first definition of `au<Later>` stays, 50 for 7.
const DEDUCED_DEP: &str = "#pragma once\nstruct Later;\n\
    template <class T> int sz(char (*)[sizeof(T)]) { return 7; }\n\
    template <class T> int sz(...) { return 50; }\n\
    template <class T> auto au() { return sz<T>(0); }\n\
    template <class T, class U> struct id { using type = U; };\n\
    template <class T> struct K { char c[sizeof(au<typename id<T, Later>::type>())]; };\n\
    struct B {};\nconstexpr int hit(const B &) { return 1; }\nnamespace legacy {}\n\
    namespace acme { constexpr int hit(const K<int> &) { return 1; } }\n";
const DEDUCED: &str = "#include \"dep/d.h\"\nnamespace legacy { struct E : B { int v; }; }\n\
    template <class T> int h(T t) requires (requires { hit(t); }) { return 0; }\n\
    int x = h(legacy::E{});\nstruct Later {};\nint zz = sizeof(K<int>) > 0;\n\
    int main() { return au<Later>(); }\n";

/// A `derived_changed` row beside a cause that is no `unsupported` one, a
/// substitution the digest could not account for. A reader with a
/// `derived_changed` row that nothing explains never enters the outcome tier,
/// so the gate asks its rows in every mode, and this one rejects.
#[test]
fn a_changed_body_beside_an_unaccounted_substitution_is_refused() {
    for standard in ["c++20", "c++23"] {
        let root = test_root(&format!("wp617-deduced-gnu-{standard}"));
        for (main, value) in [(DEDUCED, 7), (&DEDUCED.replace("legacy", "acme"), 50)] {
            let option = format!("-std={standard}");
            let exit = gnu_exit("g++-14", &root, &[&option], DEDUCED_DEP, main);
            assert!([None, Some(value)].contains(&exit), "{main}: {exit:?}");
        }
        for (mode, options) in MODES {
            let tag = format!("deduced-{mode}");
            let end = migrate_and(&tag, standard, options, "", DEDUCED_DEP, DEDUCED, |_, _| 7);
            let at = format!("{tag} {standard}: {}\n{}", end.out, end.patch);
            assert_eq!(end.exits, (7, None), "{at}");
            if options.is_empty() {
                let found = [("derived_changed", 1), ("derived_indeterminate", 1)];
                assert_eq!(end.rejected, [counts(&found)], "{at}");
                let cause = [("unaccounted substitution/unaccounted", 1)];
                assert_eq!(end.causes, [counts(&cause)], "{at}");
            }
            assert_eq!(end.frozen, ["verify_rejected"], "{at}");
        }
    }
}
