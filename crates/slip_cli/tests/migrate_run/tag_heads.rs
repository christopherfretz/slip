//! The name in the head of a class or enum definition gets no leading `::`.
//! GCC rejects such a head and Clang accepts it, so each image is built and
//! run with both.
use super::wp463_ladders::rows;
use super::wp571_split::{LADDERS, Run, migrate_at};
use super::wp636_stays::causes;
use super::*;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const ENGINE: &[&str] = &["--judged-control"];
const MODES: [&[&str]; 3] = [ENGINE, LADDERS, &[]];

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

/// Why the class of a head beside [`OTHER`] stays with the engine.
const AMBIGUOUS: &str = "reference to 'acme' is ambiguous: all of m.cpp: legacy::X";

/// What GCC builds. It rejects a program with a head that begins with `::`.
#[derive(Clone, Copy, PartialEq)]
enum Gcc {
    Both,
    OnlyImage,
    Neither,
}

/// Migrates `main` beside the read-only `dep/dep.h`. The sources and the image
/// both return 7 with Clang, and with each GCC of the host as `gcc` says.
fn migrate(standard: &str, tag: &str, dep: &str, main: &str, options: &[&str], gcc: Gcc) -> Run {
    let tag = format!("tag-heads-{tag}-{standard}{}", options.concat());
    let main = format!("#include \"dep/dep.h\"\n{main}");
    let run = migrate_at(standard, &tag, &main, &[("dep/dep.h", dep)], "", options, None);
    assert_eq!(run.code, 7, "{tag}: {}", run.patch);
    built_by_gcc(&run, standard, &run.root.join("src/m.cpp"), gcc == Gcc::Both, &tag);
    if !run.patch.is_empty() {
        built_by_gcc(&run, standard, &published(&run), gcc != Gcc::Neither, &tag);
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

/// `main` returns 7 with GCC 13 where the host has it, and with `g++`. Or both
/// reject the `::` of its head.
fn built_by_gcc(run: &Run, standard: &str, main: &Path, builds: bool, tag: &str) {
    let thirteen = oracle::find_subject(&["g++-13"]).map(|gcc| {
        let mut gcc = gcc.command();
        gcc.env("PATH", std::env::var_os("PATH").unwrap());
        gcc
    });
    for mut gcc in thirteen.into_iter().chain([proc::program("g++")]) {
        let program = run.root.join("by-gcc");
        gcc.arg(format!("-std={standard}")).arg("-w").arg("-I").arg(run.root.join("src"));
        let out = gcc.arg(main).arg("-o").arg(&program).output().unwrap();
        let said = String::from_utf8_lossy(&out.stderr);
        assert_eq!(out.status.success(), builds, "{tag} {}: {said}", main.display());
        if !builds {
            assert!(
                said.contains("global qualification of class name is invalid"),
                "{tag}: {said}"
            );
            continue;
        }
        let code = proc::program(&program).status().unwrap().code();
        assert_eq!(code, Some(7), "{tag} {}", main.display());
    }
}

/// The ordinary run holds the whole move: the plan refuses an opening of the
/// new namespace while it would be found together with a nearer `acme`.
fn assert_ambiguous(run: &Run, tag: &str) {
    assert_eq!((run.stop(), &*run.patch), ("refusal_free", ""), "{tag}: {:?}", run.summary);
    let [unit] = rows(&run.summary, "units") else { panic!("{tag}: {:?}", run.summary) };
    let reasons = rows(unit, "refusal_reasons");
    assert!(matches!(reasons, [Value::Str(why)] if why == "to_ambiguous"), "{tag}: {reasons:?}");
}

/// The engine rejects the image. What moved in the file stays for `why`, and
/// nothing is left to move (WP-636).
fn assert_stays(run: &Run, tag: &str, why: &str) {
    assert_eq!((run.stop(), &*run.patch), ("base_verified", ""), "{tag}: {:?}", run.summary);
    assert_eq!(causes(&run.root, &run.summary), [format!("diagnostic: {why}")], "{tag}");
}

/// The one changed file keeps `head`, and the rest of the move is published.
fn assert_keeps(run: &Run, tag: &str, head: &str) {
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    let image = fs::read_to_string(published(run)).unwrap();
    assert!(image.contains(head), "{tag}: {}", run.patch);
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
            let run = migrate(standard, "directive", DIRECTIVE, main, options, Gcc::Both);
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
            let run = migrate(standard, "alias", ALIASES, main, options, Gcc::Both);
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
            let run = migrate(standard, "others", DIRECTIVE, main, options, Gcc::Both);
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
/// nearer. The check of the image refuses such a head: with the engine its
/// class stays, and with site ladders the head stays as written. The ordinary run
/// has no such head to check, since its plan holds the move already.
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
            let run = migrate(standard, tag, dep, main, &[], Gcc::Both);
            assert_ambiguous(&run, tag);
            let run = migrate(standard, tag, dep, main, ENGINE, Gcc::Both);
            let incomplete = "invalid use of incomplete type '::acme::d::X::A': all of m.cpp";
            match *tag {
                "namespace" => {
                    let units = "legacy::acme::d::X; legacy::d::X";
                    assert_stays(&run, tag, &format!("{incomplete}: {units}"));
                }
                "class" => {
                    assert_stays(&run, tag, &format!("{incomplete}: legacy::acme; legacy::d::X"));
                }
                "directive" => assert_stays(&run, tag, AMBIGUOUS),
                // Only the opening that brings the other `acme` moves.
                _ => {
                    assert_keeps(&run, tag, head);
                    let edits = |l: &&str| l.starts_with(['-', '+']) && !l.contains(" m.cpp");
                    let edits: Vec<_> = run.patch.lines().filter(edits).collect();
                    let [old, new] = edits[..] else { panic!("{tag}: {}", run.patch) };
                    let acme = main.lines().find(|l| {
                        l.contains(match *tag {
                            "empty" => "namespace acme { int q(); }",
                            "alias" => "namespace acme = z;",
                            _ => "using z::acme;",
                        })
                    });
                    assert_eq!(old.strip_prefix('-'), acme, "{tag}");
                    assert_eq!(new[1..], old[1..].replace("legacy", "acme"), "{tag}");
                    assert_eq!(causes(&run.root, &run.summary), ["diagnostic: legacy::d::X"]);
                }
            }
            let run = migrate(standard, tag, dep, main, LADDERS, Gcc::Both);
            if *tag == "directive" {
                // Nothing but the head's class can move, and the head holds it.
                assert_eq!((run.stop(), &*run.patch), ("base_verified", ""), "{tag}");
            } else {
                assert_keeps(&run, tag, head);
            }
        }
    }
}

/// A `::` the author wrote goes too. GCC never built such a program.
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
            let run = migrate(standard, "written", "", main, options, Gcc::OnlyImage);
            let lines =
                ["struct acme::X::A { int value = 7; };", "struct acme::X::B { int value = 7; };"];
            assert_writes(&run, standard, &lines);
        }
    }
}

/// KNOWN LIMIT: if another `acme` is nearer, the head is held as any other.
/// With the `::` the image would build with Clang, as its source does. One
/// rule for every head is worth more than a form that one compiler takes.
#[test]
fn a_written_leading_global_qualifier_does_not_save_a_captured_head() {
    let main = "\
namespace legacy { struct X { struct A; }; }
struct ::legacy::X::A { int value = 7; };
int main() { return legacy::X::A{}.value; }
";
    for standard in STANDARDS {
        let run =
            |options| migrate(standard, "written-captured", OTHER, main, options, Gcc::Neither);
        assert_stays(&run(ENGINE), standard, AMBIGUOUS);
        assert_keeps(&run(LADDERS), standard, "\nstruct ::legacy::X::A { int value = 7; };");
        assert_ambiguous(&run(&[]), standard);
    }
}

/// KNOWN LIMIT: in a replacement list only the namespace token is renamed
/// (WP-468), so a `::` written there stays. GCC builds neither program.
#[test]
fn a_leading_global_qualifier_written_in_a_macro_body_stays() {
    let main = "\
namespace legacy { struct X { struct Inner; }; }
#define DEF struct ::legacy::X::Inner { int value = 7; };
DEF
int main() { return legacy::X::Inner{}.value; }
";
    for standard in STANDARDS {
        for options in [ENGINE, LADDERS] {
            let run = migrate(standard, "macro-body", "", main, options, Gcc::Neither);
            let line = "#define DEF struct ::acme::X::Inner { int value = 7; };";
            assert_writes(&run, standard, &[line]);
        }
    }
}

/// The path is written, or the file has a directive of its own.
#[test]
fn a_head_with_its_path_or_beside_a_directive_of_the_file_is_as_any_other_name() {
    let declared = "namespace legacy {
struct X { struct A; enum class E : int; void f(); static int s; };
}
";
    let main = "\
int main() {
  legacy::X::A a;
  legacy::X{}.f();
  return a.value & int(legacy::X::E::seven) & legacy::X::s;
}
";
    let written = format!(
        "{declared}struct legacy::X::A {{ int value = 7; }};
enum class legacy::X::E : int {{ seven = 7 }};
void legacy::X::f() {{ }}
int legacy::X::s = 7;
{main}"
    );
    let heads = "\
struct X::A { int value = 7; };
enum class X::E : int { seven = 7 };
void X::f() { }
int X::s = 7;
";
    let own = format!("{declared}using namespace legacy;\n{heads}{main}");
    for standard in STANDARDS {
        for options in MODES {
            let run = migrate(standard, "path", "", &written, options, Gcc::Both);
            let lines = [
                "struct acme::X::A { int value = 7; };",
                "enum class acme::X::E : int { seven = 7 };",
                "void acme::X::f() { }",
                "int acme::X::s = 7;",
            ];
            assert_writes(&run, standard, &lines);
            let run = migrate(standard, "own-directive", "", &own, options, Gcc::Both);
            assert_writes(&run, standard, &["using namespace acme;"]);
            assert_keeps(&run, standard, &format!("using namespace acme;\n{heads}"));
        }
    }
}
