//! The name in the head of a class or enum definition gets no leading `::`.
//! GCC rejects such a head and Clang accepts it, so each image is built and
//! run with both.
use super::wp571_split::{LADDERS, Run, migrate_at};
use super::*;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const JUDGED: &[&str] = &["--judged-control"];
const MODES: [&[&str]; 3] = [&[], LADDERS, JUDGED];

/// A read-only header which brings the names of `legacy` to file scope, and
/// one with other names for `legacy` and its inner namespaces.
const DIRECTIVE: &str = "namespace legacy { int only(); }\nusing namespace legacy;\n";
const ALIASES: &str =
    "namespace legacy { int only(); namespace d { int only(); } namespace I = d; }
namespace L = legacy;
namespace D = legacy::d;
";
/// A namespace in reach at file scope which holds another `acme`.
const OTHER: &str = "namespace other { namespace acme { int q(); } }\nusing namespace other;\n";

/// Migrates `main` beside the read-only `dep/dep.h`. The sources and the image
/// both return 7 with Clang. Unless only Clang builds the sources, each GCC of
/// the host agrees.
fn migrate(standard: &str, tag: &str, dep: &str, main: &str, options: &[&str], gcc: bool) -> Run {
    let tag = format!("tag-heads-{tag}-{standard}{}", options.concat());
    let main = format!("#include \"dep/dep.h\"\n{main}");
    let run = migrate_at(standard, &tag, &main, &[("dep/dep.h", dep)], "", options, None);
    assert_eq!(run.code, 7, "{tag}: {}", run.patch);
    if gcc {
        built_by_gcc(&run, standard, &run.root.join("src/m.cpp"), &tag);
    }
    if !run.patch.is_empty() {
        built_by_gcc(&run, standard, &published(&run), &tag);
    }
    run
}

/// The one changed file of the image, as a file beside the sources.
fn published(run: &Run) -> PathBuf {
    let image = run.root.join("image.cpp");
    let vfs = fs::read_to_string(run.root.join("vfs.json")).unwrap();
    let [_, contents] = vfs.split("\"external-contents\": \"").collect::<Vec<_>>()[..] else {
        panic!("not one changed file: {vfs}")
    };
    fs::copy(contents.split('"').next().unwrap(), &image).unwrap();
    image
}

/// `main` returns 7 with `g++`, and with GCC 13 where the host has it too.
fn built_by_gcc(run: &Run, standard: &str, main: &Path, tag: &str) {
    let thirteen = oracle::find_subject(&["g++-13"]).map(|gcc| {
        let mut gcc = gcc.command();
        gcc.env("PATH", std::env::var_os("PATH").unwrap());
        gcc
    });
    for mut gcc in std::iter::once(proc::program("g++")).chain(thirteen) {
        let program = run.root.join("by-gcc");
        gcc.arg(format!("-std={standard}")).arg("-w").arg("-I").arg(run.root.join("src"));
        let out = gcc.arg(main).arg("-o").arg(&program).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success(), "{tag} {}: {said}", main.display());
        let code = proc::program(&program).status().unwrap().code();
        assert_eq!(code, Some(7), "{tag} {}", main.display());
    }
}

fn assert_writes(run: &Run, tag: &str, lines: &[&str]) {
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    for line in lines {
        let written = run.patch.lines().any(|l| l.strip_prefix('+') == Some(line));
        assert!(written, "{tag}: {line}\n{}", run.patch);
    }
}

/// The names of the heads are found through a using-directive, so the path
/// must be added.
#[test]
fn a_head_found_through_a_directive_gets_the_path_without_a_leading_global_qualifier() {
    let main = "\
namespace legacy {
struct Base { int seven = 7; };
struct X { struct A; union B; class C; enum class E : int; enum F : int; struct G; struct H; struct I; };
template <class T> struct V { struct A; enum class E : int; struct S { int value = 1; }; };
namespace d { struct N; enum class M : int; }
}
struct X::A { int value = 7; };
union X::B { int value; };
class X::C final { public: int value = 7; };
enum class X::E : int { seven = 7 };
enum X::F : int { f = 7 };
struct X::G : Base { };
struct [[maybe_unused]] X::H { int value = 7; };
struct alignas(16) X::I { int value = 7; };
template <class T> struct V<T>::A { int value = 7; };
template <class T> enum class V<T>::E : int { seven = 7 };
template <> struct V<int>::S { int value = 7; };
struct d::N { int value = 7; };
enum class d::M : int { seven = 7 };
int main() {
  X::B b;
  b.value = X::A{}.value;
  int same = b.value & X::C{}.value & int(X::E::seven) & X::f & X::G{}.seven & X::H{}.value;
  same &= X::I{}.value & V<int>::A{}.value & int(V<int>::E::seven) & V<int>::S{}.value;
  return same & d::N{}.value & int(d::M::seven) & (alignof(X::I) == 16 ? 7 : 0);
}
";
    for standard in STANDARDS {
        for options in MODES {
            let run = migrate(standard, "directive", DIRECTIVE, main, options, true);
            let lines = [
                "struct acme::X::A { int value = 7; };",
                "union acme::X::B { int value; };",
                "class acme::X::C final { public: int value = 7; };",
                "enum class acme::X::E : int { seven = 7 };",
                "enum acme::X::F : int { f = 7 };",
                "struct acme::X::G : Base { };",
                "struct [[maybe_unused]] acme::X::H { int value = 7; };",
                "struct alignas(16) acme::X::I { int value = 7; };",
                "template <class T> struct acme::V<T>::A { int value = 7; };",
                "template <class T> enum class acme::V<T>::E : int { seven = 7 };",
                "template <> struct acme::V<int>::S { int value = 7; };",
                "struct acme::d::N { int value = 7; };",
                "enum class acme::d::M : int { seven = 7 };",
            ];
            assert_writes(&run, standard, &lines);
        }
    }
}

/// A read-only namespace alias leads the names, and its text cannot stay.
#[test]
fn a_head_found_through_an_alias_gets_the_path_without_a_leading_global_qualifier() {
    let main = "\
namespace legacy {
struct X { struct A; enum class E : int; };
template <class T> struct V { struct A; };
namespace d { struct N; struct Y { struct A; }; }
}
struct L::X::A { int value = 7; };
enum class L::X::E : int { seven = 7 };
template <class T> struct L::V<T>::A { int value = 7; };
struct D::N { int value = 7; };
namespace legacy {
struct I::Y::A { int value = 7; };
}
int main() {
  int same = legacy::X::A{}.value & int(legacy::X::E::seven) & legacy::V<int>::A{}.value;
  return same & legacy::d::N{}.value & legacy::d::Y::A{}.value;
}
";
    for standard in STANDARDS {
        for options in MODES {
            let run = migrate(standard, "alias", ALIASES, main, options, true);
            let lines = [
                "struct acme::X::A { int value = 7; };",
                "enum class acme::X::E : int { seven = 7 };",
                "template <class T> struct acme::V<T>::A { int value = 7; };",
                "struct acme::d::N { int value = 7; };",
                "struct acme::d::Y::A { int value = 7; };",
            ];
            assert_writes(&run, standard, &lines);
        }
    }
}

/// Every other place takes a leading `::` in all compilers, and keeps it.
#[test]
fn a_name_that_defines_no_tag_keeps_its_leading_global_qualifier() {
    let main = "\
namespace legacy {
struct X { struct A; };
namespace d { template <class T> struct V { int value = 7; }; }
}
struct X::A { int value = 7; };
struct X::A one;
X::A two;
struct Friend { friend struct X::A; };
template struct d::V<int>;
extern template struct d::V<long>;
template struct d::V<long>;
int main() { return one.value & two.value & d::V<int>{}.value; }
";
    for standard in STANDARDS {
        for options in MODES {
            let run = migrate(standard, "others", DIRECTIVE, main, options, true);
            let lines = [
                "struct acme::X::A { int value = 7; };",
                "struct ::acme::X::A one;",
                "::acme::X::A two;",
                "struct Friend { friend struct ::acme::X::A; };",
                "template struct ::acme::d::V<int>;",
                "extern template struct ::acme::d::V<long>;",
                "template struct ::acme::d::V<long>;",
            ];
            assert_writes(&run, standard, &lines);
        }
    }
}

/// The path without the `::` starts at the head, where another `acme` can be
/// nearer. The image is then refused, never published wrong: the ordinary run
/// publishes nothing, and with site ladders the head stays as written.
#[test]
fn a_head_that_another_name_captures_is_not_published() {
    let twin = "namespace d { struct X { struct A; }; }";
    let nested = [
        ("namespace", format!("namespace legacy {{ namespace acme {{ {twin} }} }}")),
        ("empty", "namespace legacy { namespace acme { int q(); } }".to_owned()),
        (
            "class",
            "namespace legacy { struct acme { struct d { struct X { struct A; }; }; }; }"
                .to_owned(),
        ),
        ("alias", format!("namespace z {{ {twin} }}\nnamespace legacy {{ namespace acme = z; }}")),
        (
            "using",
            "namespace z { struct acme { struct d { struct X { struct A; }; }; }; }
namespace legacy { using z::acme; }"
                .to_owned(),
        ),
    ];
    let mut programs: Vec<_> = nested
        .into_iter()
        .map(|(tag, acme)| {
            let main = format!(
                "namespace legacy {{ {twin} }}\n{acme}\nnamespace legacy {{\nstruct I::X::A {{ \
                 int value = 7; }};\n}}\nint main() {{ return legacy::d::X::A{{}}.value; }}\n"
            );
            (tag, ALIASES.to_owned(), main, "struct I::X::A {")
        })
        .collect();
    let declared = "namespace legacy { struct X { struct A; }; }\n";
    programs.push((
        "directive",
        format!("{OTHER}{DIRECTIVE}"),
        format!(
            "{declared}struct X::A {{ int value = 7; }};\nint main() {{ return X::A{{}}.value; }}\n"
        ),
        "struct X::A {",
    ));
    for (tag, dep, main, head) in &programs {
        for standard in if *tag == "namespace" { &STANDARDS[..] } else { &["c++23"] } {
            let run = migrate(standard, tag, dep, main, &[], true);
            assert_eq!(run.patch, "", "{tag} {standard}");
            for options in [LADDERS, JUDGED] {
                let run = migrate(standard, tag, dep, main, options, true);
                if !run.patch.is_empty() {
                    let image = fs::read_to_string(published(&run)).unwrap();
                    assert!(image.contains(head), "{tag} {standard}: {}", run.patch);
                }
            }
        }
    }
}

/// A `::` the author wrote goes too. GCC never built such a program.
///
/// KNOWN LIMIT: if another `acme` is nearer, the ordinary run publishes
/// nothing. With the `::` the image would build with Clang, as its source
/// does. One rule for every head is worth more than a form that one compiler
/// takes.
#[test]
fn a_written_leading_global_qualifier_of_a_head_is_dropped() {
    let main = "\
namespace legacy { struct X { struct A; struct B; }; }
struct ::legacy::X::A { int value = 7; };
struct::legacy::X::B { int value = 7; };
int main() { return legacy::X::A{}.value & legacy::X::B{}.value; }
";
    for standard in STANDARDS {
        for options in MODES {
            let run = migrate(standard, "written", "", main, options, false);
            let lines =
                ["struct acme::X::A { int value = 7; };", "struct acme::X::B { int value = 7; };"];
            assert_writes(&run, standard, &lines);
        }
        let run = migrate(standard, "written-captured", OTHER, main, &[], false);
        assert_eq!(run.patch, "", "{standard}");
    }
}

/// Heads that were right before this package: the path is written, or the
/// file has a directive of its own.
#[test]
fn zz_heads_that_were_right_before_are_unchanged() {
    let declared = "namespace legacy { struct X { struct A; enum class E : int; void f(); static int s; }; }\n";
    let main = "int main() { legacy::X::A a; legacy::X{}.f(); \
                return a.value & int(legacy::X::E::seven) & legacy::X::s; }\n";
    let written = format!(
        "{declared}struct legacy::X::A {{ int value = 7; }};\nenum class legacy::X::E : int {{ seven = 7 }};\n\
         void legacy::X::f() {{ }}\nint legacy::X::s = 7;\n{main}"
    );
    let own = format!(
        "{declared}using namespace legacy;\nstruct X::A {{ int value = 7; }};\nenum class X::E : int {{ seven = 7 }};\n\
         void X::f() {{ }}\nint X::s = 7;\n{main}"
    );
    for standard in STANDARDS {
        for options in MODES {
            let run = migrate(standard, "zz-written", "", &written, options, true);
            let lines = [
                "struct acme::X::A { int value = 7; };",
                "enum class acme::X::E : int { seven = 7 };",
                "void acme::X::f() { }",
                "int acme::X::s = 7;",
            ];
            assert_writes(&run, standard, &lines);
            let run = migrate(standard, "zz-own", "", &own, options, true);
            assert_writes(&run, standard, &["using namespace acme;"]);
            let image = fs::read_to_string(published(&run)).unwrap();
            for line in [
                "\nstruct X::A {",
                "\nenum class X::E : int {",
                "\nvoid X::f() {",
                "\nint X::s = 7;",
            ] {
                assert!(image.contains(line), "{standard} {line}: {}", run.patch);
            }
        }
    }
}

/// The spec says each candidate loses a `::` that the author wrote, and that
/// macro text has the same records. With site ladders the root is renamed in
/// the replacement list and the `::` stays.
#[test]
fn zz_a_written_leading_global_qualifier_in_a_macro_body_is_dropped() {
    let main = "\
namespace legacy { struct X { struct A; }; }
#define DEF struct ::legacy::X::A { int value = 7; };
DEF
int main() { return legacy::X::A{}.value; }
";
    for options in [LADDERS, JUDGED] {
        let run = migrate("c++20", "zz-body", "", main, options, false);
        assert!(!run.patch.contains("+#define DEF struct ::"), "{options:?}: {}", run.patch);
    }
}
