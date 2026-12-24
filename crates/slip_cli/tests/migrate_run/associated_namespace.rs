//! A dependency opens the destination of the move, and a failed substitution
//! looks something up with a class of the source namespace. The namespace of
//! that class is written from the class, not from its own view
//! (`spec/digest.md` §2.5), so the loops publish what they refused before.
//! `verify::associated_namespace_view` has the other shapes.
use super::built::{gcc, with_linker};
use super::wp438_judge::run_with_standard;
use super::wp463_ladders::report;
use super::wp584_comparisons::verified;
use super::wp584_compilers::{code_at, published};
use super::*;

const CHECK: &str = "template <class T, class U = void> struct X { static constexpr int v = 7; };
template <class T> struct V { using type = void; };
template <class T> struct X<T, typename V<decltype(LOOKUP)>::type> \
{ static constexpr int v = 9; };
";
const MAIN: &str = "#include \"dep/dep.h\"
namespace legacy { struct E { int v; }; }
int main() { return X<legacy::E>::v; }
";
const CONCEPT: &str = "template <class T> concept C = requires (T t) { t == t; };
template <class T> struct X { static constexpr int v = C<T> ? 9 : 7; };
";

/// The ladders and the engine publish the first four. A candidate of the
/// destination that does not fit is a difference, though this one shows in
/// nothing, and the row of a check of a concept has no account.
#[test]
fn a_destination_that_a_dependency_opens_does_not_refuse_the_move() {
    let candidates = "namespace acme { struct Q { }; int hit(Q); bool operator==(Q, Q); }\n";
    let mut programs = Vec::new();
    for (lookup, text) in [("call", "hit(T())"), ("comparison", "T() == T()")] {
        let check = CHECK.replace("LOOKUP", text);
        for (what, acme, right) in [
            ("empty", "namespace acme { }\n", true),
            ("both", "namespace legacy { }\nnamespace acme { }\n", true),
            ("candidate", candidates, false),
        ] {
            programs.push((format!("{lookup}-{what}"), format!("{acme}{check}"), right));
        }
    }
    programs.push(("concept".to_owned(), format!("namespace acme {{ }}\n{CONCEPT}"), false));
    for standard in ["c++20", "c++23"] {
        for (name, dep, right) in &programs {
            for (mode, option) in [("engine", "--judged-control"), ("ladders", "--site-ladders")] {
                let at = format!("associated-namespace-{name}-{mode}-{standard}");
                let root = test_root(&at);
                let declared = root.join("declared.decl");
                let options = [option, "--declared", declared.to_str().unwrap()];
                let dep = [("dep/dep.h", dep.as_str())];
                let summary = run_with_standard(&root, "40", MAIN, "", &dep, &options, standard);
                let stop = get_str(&summary, "stop_reason");
                if !right {
                    let refused = if mode == "engine" { "rejected" } else { "reader_not_accepted" };
                    assert_eq!(stop, Some(refused), "{at}");
                    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                    assert!(patch.is_empty(), "{at}: {patch}");
                    continue;
                }
                assert_eq!(stop, Some("refusal_free"), "{at}");
                if mode == "engine" {
                    let control = report(&summary).get("judged_control").unwrap();
                    assert_eq!(get_str(control, "stop"), Some("published"), "{at}: {control:?}");
                }
                let image = published(&root);
                verified(&at, &root, &declared, &image);
                for main in [&root.join("src/m.cpp"), &image] {
                    let mut compilers = vec![oracle::oracle().link()];
                    compilers.extend(
                        gcc("the programs of a namespace that a dependency opens")
                            .map(|gcc| with_linker(&gcc)),
                    );
                    for compiler in compilers {
                        assert_eq!(code_at(standard, &root, compiler, main), Some(7), "{at}");
                    }
                }
            }
        }
    }
}

const MODES: [(&str, &[&str]); 3] =
    [("engine", &["--judged-control"]), ("ladders", &["--site-ladders"]), ("ordinary", &[])];
const RETURN: &str = "int main() { return value; }\n";

/// Runs the move of `legacy` into the `acme` that the dependency opens, and
/// gives the values of the source and of the image with both compilers.
fn values(at: &str, dep: &str, main: &str, mode: &[&str], standard: &str) -> (Value, String) {
    let root = test_root(at);
    let main = format!("#include \"dep/dep.h\"\n{main}{RETURN}");
    let dep = [("dep/dep.h", dep)];
    let summary = run_with_standard(&root, "40", &main, "", &dep, mode, standard);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let mut mains = vec![root.join("src/m.cpp")];
    if !patch.is_empty() {
        mains.push(published(&root));
    }
    for main in &mains {
        let mut compilers = vec![oracle::oracle().link()];
        compilers.extend(
            gcc("the programs of a namespace that a dependency opens").map(|gcc| with_linker(&gcc)),
        );
        for compiler in compilers {
            assert_eq!(code_at(standard, &root, compiler, main), Some(7), "{at}: {patch}");
        }
    }
    (summary, patch)
}

/// The dependency opens the destination, and `legacy` has using-declarations
/// of its names. They move with everything else.
#[test]
fn a_using_declaration_of_the_destination_moves_into_it() {
    let dep = "namespace acme { constexpr int pick(int) { return 1; } struct A { int v = 2; };
struct B { constexpr int f(int) const { return 1; } }; enum class N { a = 1 };
inline namespace w { constexpr int deep(int) { return 1; } }}\n";
    let main = "namespace legacy { using ::acme::pick; using acme::A; using ::acme::deep; }
namespace legacy { struct D : ::acme::B { using B::f; }; }
namespace legacy { template <class T> constexpr int g(T x) { return pick(x); } }
constexpr int value = legacy::pick(1) + legacy::A().v + legacy::deep(1)
    + legacy::D().f(1) + legacy::g(1) + ENUM;\n";
    for standard in ["c++17", "c++20", "c++23"] {
        let main = if standard == "c++17" {
            main.replace("ENUM", "1")
        } else {
            let e = "constexpr int e() { return int(a); }";
            let used = format!("namespace legacy {{ using enum ::acme::N; {e} }}\n");
            used + &main.replace("ENUM", "legacy::e()")
        };
        for (mode, options) in MODES {
            let at = format!("import-{mode}-{standard}");
            let (summary, patch) = values(&at, dep, &main, options, standard);
            assert_eq!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}");
            let kept = patch.lines().filter(|l| l.starts_with(' ') && l.contains("legacy"));
            assert_eq!(kept.count(), 0, "{at}: {patch}");
            assert!(patch.contains("+namespace acme { using ::acme::pick;"), "{at}: {patch}");
        }
    }
}

/// After the whole move the using-declaration stands for something else, and
/// the program would give 9. No mode publishes anything.
#[test]
fn the_engine_does_not_move_a_using_declaration_to_name_something_else() {
    redirected(MODES[0]);
}

#[test]
fn the_ladders_do_not_move_a_using_declaration_to_name_something_else() {
    redirected(MODES[1]);
}

#[test]
fn an_ordinary_run_does_not_move_a_using_declaration_to_name_something_else() {
    redirected(MODES[2]);
}

fn redirected((mode, options): (&str, &[&str])) {
    let pick = "namespace acme { constexpr int pick(int) { return 7; } }\n";
    let long = "namespace legacy { constexpr int pick(long) { return 9; } }\n";
    let programs = [
        (
            "destination",
            pick,
            format!(
                "{long}namespace acme {{ using ::acme::pick; constexpr int value = pick(1L); }}
using acme::value;\n"
            ),
        ),
        (
            "nested",
            pick,
            format!(
                "{long}namespace legacy {{ namespace in {{ using ::acme::pick; }} }}
constexpr int value = legacy::in::pick(1L);\n"
            ),
        ),
        (
            "class",
            "struct Z7 { constexpr int f(int) const { return 7; } };
struct Z9 { constexpr int f(int) const { return 9; } };
using N = Z7;
namespace acme { using N = Z9; }\n",
            "namespace legacy { struct D : Z7, Z9 { using N::f; }; }
constexpr int value = legacy::D().f(1);\n"
                .to_owned(),
        ),
        (
            "enumeration",
            "enum class N { a = 7 };\nnamespace acme { enum class N { a = 9 }; }\n",
            "namespace legacy { using enum N; constexpr int e() { return int(a); } }
constexpr int value = legacy::e();\n"
                .to_owned(),
        ),
    ];
    for standard in ["c++17", "c++20", "c++23"] {
        for (name, dep, main) in &programs {
            if *name == "enumeration" && standard == "c++17" {
                continue;
            }
            let at = format!("redirected-{name}-{mode}-{standard}");
            let (summary, patch) = values(&at, dep, main, options, standard);
            assert!(patch.is_empty(), "{at}: {patch}");
            assert_ne!(get_str(&summary, "stop_reason"), Some("refusal_free"), "{at}");
        }
    }
}
