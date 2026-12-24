//! A class befriends a function, a function template or a class template that a
//! read-only file declares in the old namespace. The class moves and its friend
//! stays, so the friend is written with the path of the old namespace. Left as
//! it is, it would name a new entity of the new namespace.
use super::wp463_ladders::rows;
use super::wp571_split::{self, LADDERS, Run};
use super::*;
use std::collections::{BTreeMap, BTreeSet};

pub(super) const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
pub(super) const ENGINE: &[&str] = &["--judged-control"];
pub(super) const MODES: [&[&str]; 3] = [ENGINE, LADDERS, &[]];
/// Moves whatever becomes of the class.
const OTHER: &str = "namespace legacy { struct Other { int v = 7; }; }
int other() { return legacy::Other{}.v; }
";
pub(super) const OTHER_IMAGE: &str = "namespace acme { struct Other { int v = 7; }; }";

/// Migrates `files` beside the read-only `dep/dep.h` and `other.cpp`. The
/// sources and the image return 7 with Clang and with each GCC of the host.
pub(super) fn migrate(
    standard: &str,
    tag: &str,
    dep: &str,
    main: &str,
    files: &[(&str, &str)],
    options: &[&str],
) -> Run {
    migrate_expecting(standard, tag, dep, main, files, (options, 0))
}

/// The same for a run that ends with exit code `exit`.
pub(super) fn migrate_expecting(
    standard: &str,
    tag: &str,
    dep: &str,
    main: &str,
    files: &[(&str, &str)],
    (options, exit): (&[&str], i32),
) -> Run {
    let tag = format!("dependency-friends-{tag}-{standard}{}", options.concat());
    let dep = format!("#pragma once\n{dep}");
    let mut all = vec![("dep/dep.h", &*dep), ("other.cpp", OTHER)];
    all.extend(files);
    let flag = format!("-std={standard}");
    let run = wp571_split::migrate_expecting(&[&flag], &tag, main, &all, "", (options, exit));
    assert_eq!(run.code, 7, "{tag}: {}", run.patch);
    let units: Vec<_> = all
        .iter()
        .map(|f| f.0)
        .filter(|f| Path::new(f).extension().is_some_and(|e| e == "cpp"))
        .collect();
    let src = run.root.join("src");
    assert_eq!(by_gcc(&run.root, standard, &src, &units), 7, "{tag}: sources");
    if !run.patch.is_empty() {
        let image = image(&run);
        assert_eq!(by_gcc(&run.root, standard, &image, &units), 7, "{tag}: {}", run.patch);
    }
    run
}

/// The sources with the published files over them.
fn image(run: &Run) -> PathBuf {
    let (src, image) = (run.root.join("src"), run.root.join("image"));
    let vfs = json::parse(&fs::read(run.root.join("vfs.json")).unwrap()).unwrap();
    let written: BTreeMap<_, _> = rows(&vfs, "roots")
        .iter()
        .flat_map(|dir| {
            let at = Path::new(get_str(dir, "name").unwrap());
            rows(dir, "contents").iter().map(move |file| {
                let text = get_str(file, "external-contents").unwrap().to_owned();
                (at.join(get_str(file, "name").unwrap()), text)
            })
        })
        .collect();
    fs::create_dir_all(image.join("dep")).unwrap();
    for dir in ["", "dep"] {
        for file in fs::read_dir(src.join(dir)).unwrap().map(|f| f.unwrap().path()) {
            if file.is_file() {
                let from = written.get(&file).map_or(&*file, Path::new);
                fs::copy(from, image.join(file.strip_prefix(&src).unwrap())).unwrap();
            }
        }
    }
    image
}

/// What the program of `m.cpp` and `units` in `src` returns with GCC 13 and with
/// `g++`. Both must build it and agree. A host without GCC 13 says so.
fn by_gcc(root: &Path, standard: &str, src: &Path, units: &[&str]) -> i32 {
    let thirteen = oracle::find_subject(&["g++-13"]).map(|gcc| {
        let mut gcc = gcc.command();
        gcc.env("PATH", std::env::var_os("PATH").unwrap());
        gcc
    });
    if thirteen.is_none() {
        eprintln!("SKIP {}, GCC 13 half: no g++-13 on PATH", root.display());
    }
    let codes = thirteen.into_iter().chain([proc::program("g++")]).map(|mut gcc| {
        let program = root.join("by-gcc");
        gcc.arg(format!("-std={standard}")).arg("-w").arg("-I").arg(src);
        gcc.args(units.iter().chain([&"m.cpp"]).map(|unit| src.join(unit)));
        let out = gcc.arg("-o").arg(&program).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        proc::program(&program).status().unwrap().code().unwrap()
    });
    let codes: BTreeSet<_> = codes.collect();
    assert_eq!(codes.len(), 1, "{codes:?}");
    codes.into_iter().next().unwrap()
}

/// The changed files of the image.
pub(super) fn changed(run: &Run) -> Vec<&str> {
    let files = run.patch.lines().filter_map(|l| l.strip_prefix("+++ "));
    files.map(|l| l.split('\t').next().unwrap()).collect()
}

pub(super) fn assert_writes(run: &Run, tag: &str, lines: &[&str]) {
    assert_eq!(run.stop(), "refusal_free", "{tag}: {:?}", run.summary);
    for line in lines {
        let written = run.patch.lines().any(|l| l.strip_prefix('+') == Some(line));
        assert!(written, "{tag}: {line}\n{}", run.patch);
    }
}

/// The class with the friend stays, and the other file is published.
pub(super) fn assert_class_stays(run: &Run, tag: &str) {
    assert_writes(run, tag, &[OTHER_IMAGE]);
    let changed = changed(run);
    assert!(changed.len() == 1 && changed[0].ends_with("other.cpp"), "{tag}: {}", run.patch);
}

/// Calls `n(t)` by argument-dependent lookup from a scope that is in neither
/// namespace. `by` returns what `legacy::n` returns, 7, if that is the one
/// function found and the call is accessible, and else 9.
fn finder(n: &str) -> String {
    format!(
        "struct {n}_found {{
  template <class T> static auto by(const T &t, int) -> decltype({n}(t)) {{ return {n}(t); }}
  template <class T> static int by(const T &, long) {{ return 9; }}
}};
"
    )
}

/// `see` returns 7 if it has access to the member, and else 9.
const SEE: &str = "template <class U> static auto see(U *u, int) -> decltype(u->v) { return u->v; }
  template <class U> static int see(U *, long) { return 9; }";

fn dependency() -> String {
    let names = ["plain", "pattern", "result", "written", "written_pattern", "special"];
    let names = names.into_iter().chain(["c_function", "in_template"]);
    let finders: String = names.map(finder).collect();
    format!(
        "namespace legacy {{
struct Base {{ }};
struct Result {{ int v = 7; operator int() const {{ return v; }} }};
struct Class {{ {SEE} }};
template <class T> struct Template {{ {SEE} }};
template <class T> struct WrittenTemplate {{ {SEE} }};
inline int plain(const Base &) {{ return 7; }}
template <class T> int pattern(const T &t) {{ return t.v; }}
inline Result result(const Base &) {{ return {{}}; }}
inline int written(const Base &, int seven = 7) {{ return seven; }}
template <class T> int written_pattern(const T &t) {{ return t.v; }}
template <class T> int special(const T &t) {{ return t.v; }}
extern \"C\" inline int c_function(const Base &) {{ return 7; }}
inline int in_template(const Base &) {{ return 7; }}
}}
{finders}"
    )
}

const FORMS: &str = "#include \"dep/dep.h\"
int other();
namespace legacy {
class A1 : public Base { friend int plain(const Base &); int v = 7; };
class A2 : public Base { template <class T> friend int pattern(const T &); int v = 7; };
class A3 { template <class T> friend struct Template; int v = 7; };
class A4 { friend struct Class; int v = 7; };
class A5 : public Base { friend Result result(const Base &); int v = 7; };
class A6 : public Base { friend int legacy::written(const Base &, int); int v = 7; };
class A7 : public Base { template <class T> friend int legacy::written_pattern(const T &); int v = 7; };
class A8 { template <class T> friend struct legacy::WrittenTemplate; int v = 7; };
class A9 : public Base { friend int c_function(const Base &); int v = 7; };
class B1 : public Base { friend int special<>(const B1 &); int v = 7; };
template <class Q> class B2 : public Base { friend int in_template(const Base &); int v = 7; };
inline int local() {
  class L { friend struct Template<L>; int v = 7; } l;
  return Template<L>::see(&l, 0);
}
}
int main() {
  legacy::A3 a3;
  legacy::A4 a4;
  legacy::A8 a8;
  int all[] = {
    plain_found::by(legacy::A1{}, 0), pattern_found::by(legacy::A2{}, 0),
    legacy::Template<int>::see(&a3, 0), legacy::Class::see(&a4, 0),
    result_found::by(legacy::A5{}, 0), written_found::by(legacy::A6{}, 0),
    written_pattern_found::by(legacy::A7{}, 0), legacy::WrittenTemplate<int>::see(&a8, 0),
    c_function_found::by(legacy::A9{}, 0), special_found::by(legacy::B1{}, 0),
    in_template_found::by(legacy::B2<int>{}, 0), legacy::local(), other() };
  for (int one : all) if (one != 7) return one;
  return 7;
}
";

/// What the name of each friend becomes, and the friend without its path. That
/// one is another entity, and the value shows it. It is empty where the friend
/// would name no template or would not be called with one argument.
const WRITTEN: [(&str, &str); 12] = [
    ("friend int legacy::plain(", "friend int plain("),
    ("friend int legacy::pattern(", "friend int pattern("),
    ("friend struct ::legacy::Template;", "friend struct Template;"),
    ("friend struct ::legacy::Class;", "friend struct Class;"),
    ("legacy::result(", " result("),
    ("friend int legacy::written(", ""),
    ("friend int legacy::written_pattern(", "friend int written_pattern("),
    ("friend struct legacy::WrittenTemplate;", "friend struct WrittenTemplate;"),
    ("friend int legacy::c_function(", "friend int c_function("),
    ("friend int legacy::special<>(", ""),
    ("friend int legacy::in_template(", "friend int in_template("),
    ("friend struct ::legacy::Template<L>;", ""),
];

#[test]
fn the_class_moves_and_its_friend_is_written_with_the_old_path() {
    let dep = dependency();
    for standard in STANDARDS {
        for options in MODES {
            let run = migrate(standard, "forms", &dep, FORMS, &[], options);
            assert_writes(&run, standard, &[OTHER_IMAGE]);
            let main = run.root.join("image/m.cpp");
            let text = fs::read_to_string(&main).unwrap();
            for (written, _) in WRITTEN {
                assert!(text.contains(written), "{standard} {options:?}: {written}\n{text}");
            }
            if (standard, options) != ("c++23", ENGINE) {
                continue;
            }
            let unnoticed = WRITTEN.into_iter().filter(|(written, left)| {
                fs::write(&main, text.replace(written, left)).unwrap();
                let image = run.root.join("image");
                !left.is_empty() && by_gcc(&run.root, standard, &image, &["other.cpp"]) != 9
            });
            assert_eq!(unnoticed.collect::<Vec<_>>(), []);
        }
    }
}

/// The friend cannot be written with a path: an operator, a name from a macro,
/// a definition, an entity of an inline namespace, a friend that comes before
/// the read-only declaration, and one that names a block-scope declaration.
#[test]
fn a_class_whose_friend_cannot_be_respelled_stays() {
    let dep = "namespace legacy {
template <class T> int operator+(const T &t, int) { return t.v; }
inline int by_body() { return 7; }
inline int by_argument() { return 7; }
int defined();
template <class T> int defined_pattern(const T &);
inline int block() { return 7; }
inline int before() { return 7; }
inline namespace v1 { inline int versioned() { return 7; } }
}
";
    let main = "namespace legacy { class A0 { friend int before(); int v = 7; }; }
#include \"dep/dep.h\"
#define BODY friend int by_body();
#define FRIEND(name) friend int name();
int other();
namespace legacy {
class A1 { template <class T> friend int operator+(const T &, int); int v = 7; };
class A2 { BODY int v = 7; };
class A3 { FRIEND(by_argument) int v = 7; };
class A4 { friend int defined() { return A4{}.v; } int v = 7; };
class A5 { template <class T> friend int defined_pattern(const T &t) { return t.v; } int v = 7; };
inline namespace v1 { class A6 { friend int versioned(); int v = 7; }; }
inline int local() {
  int block();
  class L { friend int block(); int v = 7; };
  return sizeof(L) ? legacy::block() : 0;
}
}
int main() {
  legacy::A0 a0;
  legacy::A2 a2;
  legacy::A3 a3;
  legacy::A6 a6;
  int all[] = {
    legacy::A1{} + 0, legacy::by_body(), legacy::by_argument(), legacy::defined(),
    legacy::defined_pattern(legacy::A5{}), legacy::before(), legacy::versioned(), legacy::local(),
    other() };
  (void)a0, (void)a2, (void)a3, (void)a6;
  for (int one : all) if (one != 7) return one;
  return 7;
}
";
    for standard in STANDARDS {
        for options in MODES {
            let run = migrate(standard, "stays", dep, main, &[], options);
            assert_class_stays(&run, standard);
        }
    }
}

/// The dependency declares the entities by friend declarations alone, which a
/// path does not find. They are no part of the dependency.
#[test]
fn a_class_stays_with_a_friend_that_the_dependency_only_befriends() {
    let dep = "namespace legacy { struct Dep { friend int g(); template <class T> friend struct I; friend struct C; }; }\n";
    let main = "#include \"dep/dep.h\"
namespace legacy {
class A { friend int g(); template <class T> friend struct I; friend struct C; int v = 7; };
int g() { return A{}.v; }
template <class T> struct I { static int f() { return A{}.v; } };
struct C { static int f() { return A{}.v; } };
}
int main() { return legacy::g() & legacy::I<int>::f() & legacy::C::f(); }
";
    for standard in STANDARDS {
        for options in MODES {
            let run = migrate(standard, "befriended", dep, main, &[], options);
            assert_class_stays(&run, standard);
        }
    }
}

/// `m.cpp` reads the header after the read-only declarations and `reader.cpp`
/// without them, where the friend cannot be written `legacy::g`.
#[test]
fn a_class_stays_in_every_reader_if_one_cannot_name_the_friend() {
    let files = [
        (
            "a.h",
            "#pragma once\nnamespace legacy { class A { friend int g(); template <class T> friend struct I; int v = 7; }; }\n",
        ),
        ("reader.cpp", "#include \"a.h\"\nint reader() { return sizeof(legacy::A) ? 7 : 0; }\n"),
    ];
    let dep = "namespace legacy { inline int g() { return 7; } template <class T> struct I { static int f(T &t) { return t.v; } }; }\n";
    let main = "#include \"dep/dep.h\"
#include \"a.h\"
int reader();
int main() { legacy::A a; return legacy::g() & reader() & legacy::I<legacy::A>::f(a); }
";
    for standard in STANDARDS {
        for options in MODES {
            let run = migrate(standard, "reader", dep, main, &files, options);
            assert_class_stays(&run, standard);
        }
    }
}

/// An owned file declares the entities too, before the friend, and defines the
/// function: in the same unit or in another one. They stay, the class moves.
#[test]
fn the_class_moves_if_an_owned_file_declares_its_friend_too() {
    let dep = "namespace legacy { int here(); int there(); template <class T> struct I { static int f(T &t) { return t.v; } }; }\n";
    let header = "#pragma once
#include \"dep/dep.h\"
namespace legacy { int here(); template <class T> struct I; }
namespace legacy { class A { friend int here(); friend int there(); template <class T> friend struct I; int v = 7; }; }
";
    let there = "#include \"a.h\"\nint legacy::there() { return A{}.v; }\n";
    let main = "#include \"a.h\"
int legacy::here() { return A{}.v; }
int main() { legacy::A a; return legacy::here() & legacy::there() & legacy::I<legacy::A>::f(a); }
";
    for standard in STANDARDS {
        for options in MODES {
            let files = [("a.h", header), ("there.cpp", there)];
            let run = migrate(standard, "owned", dep, main, &files, options);
            assert_writes(&run, standard, &[OTHER_IMAGE]);
            let image = fs::read_to_string(run.root.join("image/a.h")).unwrap();
            let class = "namespace acme { class A { friend int legacy::here(); friend int legacy::there(); template <class T> friend struct ::legacy::I; int v = 7; }; }";
            assert!(image.contains(class), "{standard}: {image}");
        }
    }
}

/// `acme::legacy::g` is nearer to the friend than `legacy::g`, so only
/// `::legacy::g` names it. The engine has that candidate.
#[test]
fn a_nearer_namespace_of_the_old_name_is_not_befriended() {
    let dep = "namespace legacy { inline int g() { return 7; } }
namespace acme { namespace legacy { inline int g() { return 9; } } }
";
    let main = "#include \"dep/dep.h\"
namespace legacy { class A { friend int g(); int v = 7; }; }
int main() { return sizeof(legacy::A) ? legacy::g() : 0; }
";
    for standard in STANDARDS {
        for options in MODES {
            let run = migrate(standard, "nearer", dep, main, &[], options);
            if options == ENGINE {
                let class = "namespace acme { class A { friend int ::legacy::g(); int v = 7; }; }";
                assert_writes(&run, standard, &[OTHER_IMAGE, class]);
            } else {
                assert_class_stays(&run, standard);
            }
        }
    }
}

/// A read-only template of a third namespace finds the friend by
/// argument-dependent lookup, which the move of the class would end. The engine
/// refuses the image, as it does for such a call without any friend.
#[test]
fn a_friend_that_a_third_namespace_finds_through_the_class_is_not_lost() {
    let dep = |lookups: &str| {
        format!(
            "namespace legacy {{
template <class T> int g(const T &t) {{ return t.v; }}
template <class T> int operator+(const T &t, int) {{ return t.v; }}
}}
namespace third {{ {lookups} }}
"
        )
    };
    let call = "template <class T> auto call(const T &t, int) -> decltype(g(t)) { return g(t); }
template <class T> int call(const T &, long) { return 9; }";
    let plus = "template <class T> auto call(const T &t, int) -> decltype(t + 1) { return t + 1; }
template <class T> int call(const T &, long) { return 9; }";
    let must = "template <class T> int call(const T &t, int) { return g(t); }";
    let named = "template <class T> friend int g(const T &);";
    let operator = "template <class T> friend int operator+(const T &, int);";
    for (tag, lookup, friend) in
        [("call", call, named), ("must", must, named), ("plus", plus, operator)]
    {
        let main = format!(
            "#include \"dep/dep.h\"
namespace legacy {{ class A {{ {friend} int v = 7; }}; }}
int main() {{ return third::call(legacy::A{{}}, 0); }}
"
        );
        for standard in STANDARDS {
            for options in MODES {
                let run = migrate(standard, tag, &dep(lookup), &main, &[], options);
                if options == ENGINE && tag != "plus" {
                    assert_eq!((run.stop(), &*run.patch), ("rejected", ""), "{tag} {standard}");
                } else {
                    assert_class_stays(&run, tag);
                }
            }
        }
    }
}

/// Known limit: the friend is no reason for the class to stay, but a lookup from
/// a third namespace is one. The engine refuses the image and publishes nothing.
#[test]
fn known_limit_a_lookup_from_a_third_namespace_leaves_the_engine_with_nothing() {
    let dep = "namespace legacy {
struct I { };
template <class T> int g(T *) { return 7; }
}
namespace third {
template <class T> auto call(T *t, int) -> decltype(g(t)) { return g(t); }
template <class T> int call(T *, long) { return 9; }
}
";
    let class = ("class", "class A { friend struct I; };", "A");
    let template = ("template", "template <class Q> class A { friend struct I; };", "A<int>");
    for (tag, class, name) in [class, template] {
        let main = format!(
            "#include \"dep/dep.h\"
namespace legacy {{ {class} }}
int main() {{ legacy::{name} a; return third::call(&a, 0); }}
"
        );
        for standard in STANDARDS {
            for options in MODES {
                let tag = format!("lookup-{tag}");
                let run = migrate(standard, &tag, dep, &main, &[], options);
                if options == ENGINE {
                    assert_eq!((run.stop(), &*run.patch), ("rejected", ""), "{tag} {standard}");
                } else {
                    assert_class_stays(&run, &tag);
                }
            }
        }
    }
}

/// Known limit: a C function has a second name at file scope, where the owned
/// file defines it. The class stays, but the engine publishes nothing.
#[test]
fn known_limit_a_c_function_defined_at_file_scope_beside_the_friend() {
    let dep = "namespace legacy { extern \"C\" int c_function(int); }\n";
    let main = "#include \"dep/dep.h\"
namespace legacy { class A { friend int c_function(int); int v = 7; }; }
extern \"C\" int c_function(int x) { return x; }
int main() { return sizeof(legacy::A) ? legacy::c_function(7) : 0; }
";
    for standard in STANDARDS {
        for options in MODES {
            let run = migrate(standard, "c-definition", dep, main, &[], options);
            if options == ENGINE {
                assert_eq!((run.stop(), &*run.patch), ("rejected", ""), "{standard}");
            } else {
                assert_class_stays(&run, standard);
            }
        }
    }
}
