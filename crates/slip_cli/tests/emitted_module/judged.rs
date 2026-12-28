//! Images written by hand, each compared with its source by the compiler of
//! the command (`spec/landed/migrate/WP-713.md`).

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use slip_exec::jobserver::Pool;
use slip_exec::process::{self, Limits};
use slip_model::{Digest, Observer};

use crate::emitted::build::find_program;
use crate::emitted::tests::{observer, scratch, script, write};
use crate::emitted::{Answer, ByOrder, Compilers, Judge, Reader, Rule};
use crate::{rows, why};

/// WP-713 §1, §7 and §8, with the compiler this machine has: a reader whose
/// compiler reads no changed file has no answer, one without a list of its
/// files is refused, and so is a change of what is emitted. The third reads
/// the changed file although the front end's list does not have it.
#[test]
fn wp713_each_reader_of_a_change_has_an_answer() {
    let dir = scratch("readers");
    let header = write(&dir, "a.h", "namespace legacy { inline int f() { return 1; } }\n");
    let text = "#include \"a.h\"\nint g() { return NS::f(); }\n";
    let alone = "int alone() { return 1; }\n";
    let readers = [
        ("a.cpp", "-DNS=legacy", text),
        ("b.cpp", "-DNS=acme", text),
        ("c.cpp", "-DNS=legacy", text),
        ("d.cpp", "-DNS=legacy", alone),
    ];
    let observers: Vec<Observer> = (1..)
        .zip(readers)
        .map(|(n, (name, define, text))| {
            write(&dir, name, text);
            observer(n, &dir, &["clang++-19", "-std=c++20", "-O1", define, name])
        })
        .collect();
    let judge = Judge::new(
        dir.join("run"),
        &observers,
        &Compilers::default(),
        Pool::none(),
        Limits::default(),
        0,
        &mut |line| panic!("{line}"),
    )
    .unwrap();
    let asked = |inputs: [Option<&[&str]>; 4]| {
        let files = |names: &[&str]| names.iter().map(|n| dir.join(n)).collect();
        let readers = observers.iter().zip(inputs);
        readers
            .map(|(observer, inputs)| Reader { observer, inputs: inputs.map(files) })
            .collect::<Vec<_>>()
    };
    let ask = |judge: &Judge, readers: &[Reader<'_>], text: &str| {
        let changed = [(header.clone(), text.as_bytes().to_vec())].into();
        let near = |_: &Observer, _: &BTreeSet<PathBuf>| [dir.to_path_buf()].into();
        judge.compare(readers, &changed, &near, &|_| Ok(rows(&[]))).unwrap().0
    };
    let both = |value: u8| {
        format!(
            "namespace acme {{ inline int f() {{ return {value}; }} }}\nnamespace legacy = acme;\n"
        )
    };
    let readers = asked([Some(&["a.cpp", "a.h"]), None, Some(&["c.cpp"]), Some(&["d.cpp"])]);
    let said = ask(&judge, &readers, &both(1));
    let [first, second, third] = [1, 2, 3].map(|n| said.get(&Digest([n; 32])));
    let Some(Answer::Same(same)) = first else { panic!("{said:?}") };
    assert_eq!(third, first);
    // `f` is inlined: nothing that holds a name that moved is left.
    assert_eq!((same.entities, same.moved, &same.library), (1, 0, &None));
    assert!(same.version.contains("clang version 19"), "{same:?}");
    assert_eq!(said.len(), 3);
    assert_eq!(why(second.unwrap()), "the front end does not say which files it read");

    let lists: [Option<&[&str]>; 4] =
        [Some(&["a.cpp", "a.h"]), Some(&["b.cpp", "a.h"]), Some(&["c.cpp"]), Some(&["d.cpp"])];
    let readers = asked(lists);
    let said = ask(&judge, &readers, &both(2));
    for n in [1, 3] {
        assert!(why(&said[&Digest([n; 32])]).starts_with("the compiler emits something else: "));
    }
    // The source of the second does not compile.
    let second = why(&said[&Digest([2; 32])]);
    assert!(second.starts_with("source: does not compile: "), "{second}");

    let written = "/no/clang++-19";
    let absent = observer(1, &dir, &[written, "-DNS=legacy", "a.cpp"]);
    let options = Compilers { not_compiled: [written.into()].into(), ..Compilers::default() };
    let judge = Judge::new(
        dir.join("run"),
        std::slice::from_ref(&absent),
        &options,
        Pool::none(),
        Limits::default(),
        0,
        &mut |_| {},
    )
    .unwrap();
    let readers = [Reader { observer: &absent, inputs: Some([header.clone()].into()) }];
    let said = ask(&judge, &readers, &both(1));
    let not_compiled = Answer::NotCompiled { compiler: written.into() };
    assert_eq!(said[&Digest([1; 32])], not_compiled);
}

/// WP-713 §2: each of two readers is right by itself, and one symbol of the
/// source is two of the image. A reader without rows is refused.
#[test]
fn wp713_two_readers_that_give_a_symbol_two_names_are_refused() {
    let text = "#include \"a.h\"\nint OWN() { return NS::f(1); }\n";
    let header = |a: &str, b: &str| {
        let f = |space: &str| format!("namespace {space} {{ int f(int); }}\n");
        format!("#ifdef A\n{}#else\n{}#endif\n", f(a), f(b))
    };
    for compiler in ["g++", "clang++-19"] {
        for standard in ["-std=c++20", "-std=c++23"] {
            let at = format!("{compiler} {standard}");
            let dir = scratch(&format!("conflict-{compiler}{standard}"));
            let readers = ["a.cpp", "b.cpp"].map(|name| {
                write(&dir, name, &text.replace("OWN", &name[..1]));
                let define = if name == "a.cpp" { "-DA" } else { "-DB" };
                (name, define)
            });
            let file = write(&dir, "a.h", &header("legacy", "legacy"));
            let answers = |a: &str, b: &str, rows: bool| {
                let observers: Vec<Observer> = (1..)
                    .zip(&readers)
                    .map(|(n, (name, define))| {
                        observer(
                            n,
                            &dir,
                            &[compiler, standard, "-O1", define, "-include", "n.h", name],
                        )
                    })
                    .collect();
                let names = |a: &str, b: &str| {
                    format!("#ifdef A\n#define NS {a}\n#else\n#define NS {b}\n#endif\n")
                };
                let shared = write(&dir, "n.h", &names("legacy", "legacy"));
                let judge = Judge::new(
                    dir.join("run"),
                    &observers,
                    &Compilers::default(),
                    Pool::none(),
                    Limits::default(),
                    0,
                    &mut |line| panic!("{line}"),
                )
                .unwrap();
                let asked: Vec<_> = observers
                    .iter()
                    .map(|observer| {
                        let inputs = Some(
                            [
                                dir.join(&*String::from_utf8_lossy(&observer.main.path)),
                                file.clone(),
                                shared.clone(),
                            ]
                            .into(),
                        );
                        Reader { observer, inputs }
                    })
                    .collect();
                let changed = [
                    (file.clone(), header(a, b).into_bytes()),
                    (shared.clone(), names(a, b).into_bytes()),
                ];
                let near = |_: &Observer, _: &BTreeSet<PathBuf>| [dir.to_path_buf()].into();
                let of_reader = |reader: &Observer| {
                    let space = if reader.id == Digest([1; 32]) { a } else { b };
                    let now = format!("_ZN{}{space}1fEi", space.len());
                    if rows {
                        Ok(crate::rows(&[("_ZN6legacy1fEi", &now)]))
                    } else {
                        Err("no rows".into())
                    }
                };
                let said = judge.compare(&asked, &changed.into(), &near, &of_reader).unwrap().0;
                [1, 2].map(|n| said[&Digest([n; 32])].clone())
            };
            for same in answers("acme", "acme", true) {
                assert!(matches!(same, Answer::Same(_)), "{at}: {same:?}");
            }
            for said in answers("acme", "other", true) {
                let Answer::Refused { why, first, .. } = &said else { panic!("{at}: {said:?}") };
                assert!(why.starts_with("two commands do not agree on the name"), "{at}: {why}");
                assert_eq!(first.as_deref(), Some("_ZN6legacy1fEi"), "{at}");
            }
            for said in answers("acme", "acme", false) {
                assert_eq!(why(&said), "no rows", "{at}");
            }
        }
    }
}

/// WP-713 §1: an image by hand, whatever the front end says of it. `S` of
/// `acme` is two types, and Clang refuses the image. g++ takes the `int` of
/// the unnamed namespace without a message, and so calls the other `which`.
#[test]
fn wp713_an_image_that_only_gcc_accepts_is_compared_as_gcc_reads_it() {
    let text = "namespace legacy { struct S { int v; }; }
namespace acme { using namespace legacy; namespace { typedef int S; } }
int which(legacy::S *) { return 1; }
int which(void *) { return 2; }
int f() { struct legacy::S *p = nullptr; return which(p); }
";
    let image = text.replace("struct legacy::S *p", "struct acme::S *p");
    for standard in ["-std=c++17", "-std=c++20", "-std=c++23"] {
        for (compiler, expected) in [
            // The instruction before the name is another on each machine.
            ("g++", [" _Z5whichPN6legacy1SE` became `", " _Z5whichPv`"]),
            ("clang++-19", ["image: does not compile: "; 2]),
        ] {
            let dir = scratch(&format!("only-gcc-{compiler}{standard}"));
            let main = write(&dir, "a.cpp", text);
            let reader = observer(1, &dir, &[compiler, standard, "a.cpp"]);
            let judge = Judge::new(
                dir.join("run"),
                std::slice::from_ref(&reader),
                &Compilers::default(),
                Pool::none(),
                Limits::default(),
                0,
                &mut |line| panic!("{line}"),
            )
            .unwrap();
            let readers = [Reader { observer: &reader, inputs: Some([main.clone()].into()) }];
            let answer = |image: &str| {
                let changed = [(main.clone(), image.as_bytes().to_vec())].into();
                let near = |_: &Observer, _: &BTreeSet<PathBuf>| [dir.to_path_buf()].into();
                let said = judge.compare(&readers, &changed, &near, &|_| Ok(rows(&[]))).unwrap().0;
                said[&reader.id].clone()
            };
            let said = answer(&image);
            let refused = expected.iter().all(|text| why(&said).contains(text));
            assert!(refused, "{compiler} {standard}: {said:?}");
            let same = answer(&format!("{text}// changed\n"));
            assert!(matches!(same, Answer::Same(_)), "{compiler} {standard}: {same:?}");
        }
    }
}

/// WP-713 §1: the front end models Clang, and the build is g++. In the image,
/// written by hand, the `Arg` of the friend is `acme::Arg` for Clang, as in the
/// source. g++ looks it up from `legacy`, takes the global one and so
/// befriends another `h`: `acme::Text` keeps `s` from `h(acme::Arg)`, which
/// returns 9 and not 7. Verify has only Clang's answer, so the comparison has
/// to refuse the image by itself, and with Clang it has nothing to refuse.
#[test]
fn wp713_a_friend_that_gcc_looks_up_elsewhere_is_compared_as_the_build_reads_it() {
    let dep = "namespace legacy {
template <class V> concept Reads = requires { typename V::T().s; };
template <class V> int h(V) { if constexpr (Reads<V>) return typename V::T().s; else return 9; }
}
";
    let text = "#include \"dep/dep.h\"
#define ARG Arg
struct Arg { int v; };
inline int f(ARG a) { return a.v; }
namespace legacy { class Text; class Arg { public: typedef Text T; };
class Text { friend int h<>(ARG); int s; public: Text() : s(7) {} }; }
int main() { return f({7}) == 7 ? legacy::h(legacy::Arg()) : 1; }
";
    let wrong = text
        .replace("namespace legacy", "namespace acme")
        .replace("friend int h", "friend int legacy::h")
        .replace("legacy::Arg()", "acme::Arg()");
    let right = wrong.replace("h<>(ARG)", "h<>(acme::ARG)");
    let symbols = [
        ("_ZN6legacy4TextC1Ev", "_ZN4acme4TextC1Ev"),
        ("_ZN6legacy4TextC2Ev", "_ZN4acme4TextC2Ev"),
        ("_ZN6legacy4TextC5Ev", "_ZN4acme4TextC5Ev"),
        ("_ZN6legacy1hINS_3ArgEEEiT_", "_ZN6legacy1hIN4acme3ArgEEEiT_"),
    ];
    let old = find_program("g++-13".as_ref(), Path::new("/")).map(|_| "g++-13");
    for compiler in ["g++", "clang++-19"].into_iter().chain(old) {
        for standard in ["-std=c++20", "-std=c++23"] {
            let at = format!("{compiler} {standard}");
            let dir = scratch(&format!("friend-{compiler}{standard}"));
            let read = write(&dir, "dep/dep.h", dep);
            let main = write(&dir, "a.cpp", text);
            let returns = |text: &str| {
                let own = dir.join("built");
                write(&own, "dep/dep.h", dep);
                let file = write(&own, "a.cpp", text);
                let mut build = process::command(compiler);
                build.args([standard, "-w", "-o"]).arg(own.join("a")).arg(file);
                assert!(build.status().unwrap().success(), "{at}: {text}");
                process::command(own.join("a")).status().unwrap().code()
            };
            let gcc = compiler != "clang++-19";
            assert_eq!([text, &right].map(returns), [Some(7); 2], "{at}");
            assert_eq!(returns(&wrong), Some(if gcc { 9 } else { 7 }), "{at}");
            let reader = observer(1, &dir, &[compiler, standard, "a.cpp"]);
            let judge = Judge::new(
                dir.join("run"),
                std::slice::from_ref(&reader),
                &Compilers::default(),
                Pool::none(),
                Limits::default(),
                0,
                &mut |line| panic!("{line}"),
            )
            .unwrap();
            let listed = [main.clone(), read].into();
            let readers = [Reader { observer: &reader, inputs: Some(listed) }];
            let answer = |image: &str| {
                let changed = [(main.clone(), image.as_bytes().to_vec())].into();
                let near = |_: &Observer, _: &BTreeSet<PathBuf>| [dir.to_path_buf()].into();
                let said =
                    judge.compare(&readers, &changed, &near, &|_| Ok(rows(&symbols))).unwrap().0;
                said[&reader.id].clone()
            };
            let same = answer(&right);
            assert!(matches!(same, Answer::Same(_)), "{at}: {same:?}");
            let said = answer(&wrong);
            if gcc {
                let Answer::Refused { why, first, .. } = &said else { panic!("{at}: {said:?}") };
                // `h` calls the constructor in the source, and returns 9 in the image.
                assert_eq!(first.as_deref(), Some("_ZN6legacy1hIN4acme3ArgEEEiT_"), "{at}");
                assert!(why.starts_with("the compiler emits something else: "), "{at}: {why}");
            } else {
                assert!(matches!(said, Answer::Same(_)), "{at}: {said:?}");
            }
        }
    }
}

/// WP-713 §1, §5 and §6: the compiler reads a second changed file that the
/// front end's list does not have, and through it files of other directories
/// by relative paths. Each round sees that file as its image has it, also
/// where nothing else changed since the round before.
///
/// KNOWN LOSS: a third one that is reached through a directory where the
/// front end read nothing is refused by name.
#[test]
fn wp713_a_second_changed_file_that_only_the_compiler_reads() {
    for compiler in ["g++", "clang++-19"] {
        for standard in ["-std=c++17", "-std=c++20", "-std=c++23"] {
            let at = format!("{compiler} {standard}");
            let dir = scratch(&format!("second-{compiler}{standard}"));
            for sub in ["own", "beside", "far"] {
                fs::create_dir(dir.join(sub)).unwrap();
            }
            let main = "#include \"own/a.h\"\n#if __GNUC__\n#include \"beside/b.h\"\n#endif\n\
                        int g() { return legacy::f() + legacy::h(); }\n";
            let main = write(&dir, "a.cpp", main);
            let f = "namespace legacy { inline int f() { return 1; } }\n";
            let first = write(&dir, "own/a.h", f);
            let h = "#include \"near.h\"\n#include \"../far/c.h\"\n\
                     namespace legacy { inline int h() { return NEAR + FAR; } }\n";
            let second = write(&dir, "beside/b.h", h);
            write(&dir, "beside/near.h", "#define NEAR 2\n");
            write(&dir, "far/c.h", "#include \"../beside/d.h\"\n#define FAR 3\n");
            let reader = observer(1, &dir, &[compiler, standard, "-O1", "a.cpp"]);
            let third = write(&dir, "beside/d.h", "// d\n");
            let judge = Judge::new(
                dir.join("run"),
                std::slice::from_ref(&reader),
                &Compilers::default(),
                Pool::none(),
                Limits::default(),
                0,
                &mut |line| panic!("{line}"),
            )
            .unwrap();
            let listed = [main.clone(), first.clone()].into();
            let readers = [Reader { observer: &reader, inputs: Some(listed) }];
            // As the run gives them: the directories of the files it knows of.
            let near = |_: &Observer, files: &BTreeSet<PathBuf>| {
                files.iter().filter_map(|f| f.parent().map(Path::to_owned)).collect()
            };
            let ask = |second_text: &str, third_text: &str| {
                let moved = |text: &str| {
                    text.replace("namespace legacy", "namespace acme")
                        + "namespace legacy = acme;\n"
                };
                let mut changed = vec![(&first, moved(f)), (&second, moved(second_text))];
                if third_text != "// d\n" {
                    changed.push((&third, third_text.to_owned()));
                }
                let changed = changed.into_iter();
                let changed =
                    changed.map(|(path, text)| (path.clone(), text.into_bytes())).collect();
                judge.compare(&readers, &changed, &near, &|_| Ok(rows(&[]))).unwrap().0[&reader.id]
                    .clone()
            };
            let wrong = h.replace("NEAR + FAR", "NEAR * FAR");
            for _ in 0..2 {
                let right = ask(h, "// d\n");
                assert!(matches!(right, Answer::Same(_)), "{at}: {right:?}");
                let said = ask(&wrong, "// d\n");
                assert!(
                    why(&said).starts_with("the compiler emits something else"),
                    "{at}: {said:?}"
                );
            }
            let lost = ask(h, "// changed\n");
            assert!(
                why(&lost).ends_with("beside/d.h of the source for the image"),
                "{at}: {lost:?}"
            );
        }
    }
}

/// The answer for `a.cpp`, compiled as `argv`, whose text is `source` and in
/// the image `image`.
fn by_hand(
    dir: &Path,
    argv: &[&str],
    options: &Compilers,
    [source, image]: [&str; 2],
    symbols: &[(&str, &str)],
) -> Answer {
    let main = write(dir, "a.cpp", source);
    let reader = observer(1, dir, argv);
    let run = dir.join("run");
    let _ = fs::remove_dir_all(&run);
    let readers = std::slice::from_ref(&reader);
    let judge =
        Judge::new(run, readers, options, Pool::none(), Limits::default(), 0, &mut |_| {}).unwrap();
    let readers = [Reader { observer: &reader, inputs: Some([main.clone()].into()) }];
    let changed = [(main, image.as_bytes().to_vec())].into();
    let near = |_: &Observer, _: &BTreeSet<PathBuf>| [dir.to_path_buf()].into();
    let said = judge.compare(&readers, &changed, &near, &|_| Ok(rows(symbols))).unwrap().0;
    said[&reader.id].clone()
}

/// WP-713 §7: a compiler that reads another C++ library than the front end is
/// refused, whichever of the two texts has the library's header.
#[test]
fn wp713_another_library_is_refused_on_either_side() {
    let without = "int f() { return 7; }\n".to_owned();
    let with = format!("#include <cstddef>\n{without}");
    for compiler in ["g++", "clang++-19"] {
        for standard in ["-std=c++20", "-std=c++23"] {
            let at = format!("{compiler} {standard}");
            let dir = scratch(&format!("library-{compiler}{standard}"));
            let other = dir.join("include/c++/1");
            fs::create_dir_all(&other).unwrap();
            write(&other, "cstddef", "#pragma once\n");
            let line = format!("exec {compiler} -nostdinc++ -isystem {} \"$@\"", other.display());
            let own = script(&dir, "other", &line);
            let same = script(&dir, "same", &format!("exec {compiler} \"$@\""));
            let answer = |program: &Path, source: &str, image: &str| {
                let options = Compilers {
                    named: [(compiler.as_bytes().to_vec(), program.to_owned())].into(),
                    ..Compilers::default()
                };
                let image = format!("{image}// changed\n");
                by_hand(&dir, &[compiler, standard, "a.cpp"], &options, [source, &image], &[])
            };
            for (source, image) in [(&with, &with), (&with, &without), (&without, &with)] {
                let said = answer(&own, source, image);
                let why = why(&said);
                assert!(why.starts_with("library mismatch: "), "{at}: {why}");
                assert!(why.ends_with("include/c++/1"), "{at}: {why}");
                let said = answer(&same, source, image);
                assert!(matches!(said, Answer::Same(_)), "{at}: {said:?}");
            }
            // Without a header of a library there is nothing to tell apart.
            let said = answer(&own, &without, &without);
            assert!(matches!(said, Answer::Same(_)), "{at}: {said:?}");
        }
    }
}

/// WP-713 §2: `h` moves, and its name holds the lambda in `k`, for which the
/// front end gives no name. In the wrong image `k` moves too, and `g` is there
/// another function: 1 and not 7. `h` is paired by its order in both, and what it
/// does tells them apart (WP-862 §1).
#[test]
fn wp862_a_name_that_holds_a_lambda_is_paired_by_its_order() {
    let source = "constexpr int g(int) { return 7; }
namespace acme { constexpr int g(int) { return 1; } }
namespace legacy { template <auto F> int h() { return F(); } }
namespace legacy { inline int k() { return legacy::h<[] { return g(0); }>(); } }
int main() { return legacy::k(); }
";
    let right = source
        .replacen("namespace legacy { template", "namespace acme { template", 1)
        .replace("legacy::h<", "acme::h<");
    let wrong = right
        .replace("namespace legacy { inline", "namespace acme { inline")
        .replace("legacy::k()", "acme::k()");
    for compiler in ["g++", "clang++-19"] {
        for standard in ["-std=c++20", "-std=c++23"] {
            let at = format!("{compiler} {standard}");
            let dir = scratch(&format!("lambda-{compiler}{standard}"));
            let g = [("_Z1gi", "_Z1gi"), ("_ZN4acme1gEi", "_ZN4acme1gEi")];
            let k = [g[0], g[1], ("_ZN6legacy1kEv", "_ZN4acme1kEv")];
            for (image, symbols) in [(&right, &g[..]), (&wrong, &k)] {
                let argv = [compiler, standard, "a.cpp"];
                let said = by_hand(&dir, &argv, &Compilers::default(), [source, image], symbols);
                if image == &right {
                    assert!(matches!(said, Answer::Same(_)), "{at}: {said:?}");
                    continue;
                }
                let differs = why(&said).starts_with("the compiler emits something else: ");
                assert!(differs, "{at}: {said:?}");
            }
        }
    }
}

/// WP-713 §2: a vtable, a VTT, the typeinfo and the name of a class that moves
/// have the front end's names, and are compared like any other object. A class
/// that is another one in the image differs in one of them. A thunk and a
/// construction vtable have no name and are paired by their order (WP-862 §1).
#[test]
fn wp713_the_tables_of_a_class_are_compared() {
    let bases = "struct A { virtual int a() { return 1; } virtual ~A() {} };
struct B { virtual int b() { return 2; } };
struct M : virtual B {};
struct C { virtual int c() { return 3; } };
";
    let class = "struct S : A, B { int a() override { return 7; } int s = 3; };";
    let changed = [
        (
            "one more virtual function",
            class.replace("int s", "virtual int c() { return 4; } int s"),
        ),
        ("an override that is gone", class.replace("int a() override", "int a(long)")),
        ("the other order of the bases", class.replace("A, B", "B, A")),
        ("a base that is not public", class.replace("A, B", "A, protected B")),
        ("a base that is gone", class.replace("A, B", "A")),
        ("a virtual base", class.replace("A, B", "A, virtual B")),
    ];
    // Nothing but the class itself changes, so every other name is written out.
    let program = |space: &str, class: &str| {
        format!(
            "#include <typeinfo>\n{bases}namespace {space} {{ {class} }}\n\
             A *make() {{ return new {space}::S; }}\n\
             const std::type_info &type() {{ return typeid({space}::S); }}\n"
        )
    };
    let pairs: Vec<(String, String)> = [
        "_ZTVNXE", "_ZTTNXE", "_ZTINXE", "_ZTSNXE", "_ZNXC2Ev", "_ZNXC1Ev", "_ZNXC5Ev", "_ZNXD0Ev",
        "_ZNXD1Ev", "_ZNXD2Ev", "_ZNXD5Ev", "_ZNX1aEv", "_ZNX1cEv", "_ZNX1bEv", "_ZNX1aEl",
    ]
    .iter()
    .map(|name| (name.replace('X', "6legacy1S"), name.replace('X', "4acme1S")))
    .collect();
    let pairs: Vec<(&str, &str)> = pairs.iter().map(|(a, b)| (&**a, &**b)).collect();
    for compiler in ["g++", "clang++-19"] {
        for standard in ["-std=c++20", "-std=c++23"] {
            for level in ["-O0", "-O2"] {
                let at = format!("{compiler} {standard} {level}");
                let dir = scratch(&format!("tables-{compiler}{standard}{level}"));
                let argv = [compiler, standard, level, "a.cpp"];
                let answer = |before: &str, after: &str| {
                    let texts = [&*program("legacy", before), &*program("acme", after)];
                    by_hand(&dir, &argv, &Compilers::default(), texts, &pairs)
                };
                let (_, virtual_base) = &changed[5];
                for right in [class, virtual_base] {
                    let same = answer(right, right);
                    assert!(matches!(same, Answer::Same(_)), "{at}: {same:?}");
                }
                for (what, other) in &changed {
                    for said in [answer(class, other), answer(other, class)] {
                        assert!(matches!(said, Answer::Refused { .. }), "{at}, {what}: {said:?}");
                    }
                }
                let thunk = class.replace("int s", "int b() override { return 5; } int s");
                let base = class.replace("A, B", "A, M");
                for right in [&thunk, &base] {
                    let same = answer(right, right);
                    assert!(matches!(same, Answer::Same(_)), "{at}: {same:?}");
                }
                // Another function behind the thunk, a thunk for another place
                // of the base, one more thunk, and another base.
                for (one, other) in [
                    (&thunk, thunk.replace("return 5", "return 6")),
                    (&thunk, thunk.replace("A, B", "A, C, B")),
                    (&thunk, class.to_owned()),
                    (&base, class.to_owned()),
                    (&base, base.replace("A, M", "M, A")),
                ] {
                    for said in [answer(one, &other), answer(&other, one)] {
                        assert!(matches!(said, Answer::Refused { .. }), "{at}: {other}: {said:?}");
                    }
                }
            }
        }
    }
}

/// WP-713 §2: `dep::r` stays, and only the image has a row for it, because a
/// rule is about the old namespace. Its name is the same on both sides, which
/// places it. Once `legacy::g` moves to that very name, the text no longer
/// tells which of the two is called.
#[test]
fn wp713_a_name_that_stays_needs_no_row_on_both_sides() {
    let program = |space: &str, other: &str| {
        format!(
            "namespace dep {{ int r() asm(\"{other}\"); }}
namespace {space} {{ int g(); }}
int main() {{ return {space}::g() + 2 * dep::r(); }}
"
        )
    };
    for compiler in ["g++", "clang++-19"] {
        for standard in ["-std=c++20", "-std=c++23"] {
            let at = format!("{compiler} {standard}");
            let dir = scratch(&format!("stays-{compiler}{standard}"));
            let answer = |other: &str| {
                let texts = [&*program("legacy", other), &*program("acme", other)];
                let symbols = [("_ZN6legacy1gEv", "_ZN4acme1gEv"), ("", other)];
                by_hand(
                    &dir,
                    &[compiler, standard, "a.cpp"],
                    &Compilers::default(),
                    texts,
                    &symbols,
                )
            };
            let right = answer("_ZN3dep1rEv");
            assert!(matches!(right, Answer::Same(_)), "{at}: {right:?}");
            let taken = answer("_ZN4acme1gEv");
            let Answer::Refused { why, first, .. } = &taken else { panic!("{at}: {taken:?}") };
            assert_eq!(first.as_deref(), Some("_ZN4acme1gEv"), "{at}: {why}");
            assert!(why.contains("one entity in the source and another"), "{at}: {why}");
        }
    }
}

/// WP-862 §2: what one reader cannot see. The image is written by hand, the
/// front end names nothing, and each reader is a file with its own source and
/// image. Alone, the first is right: `old` became `other` with the same body.
/// If a second file has an `other` of its own, or keeps `old`, two functions
/// have become one, or one has become two. A second file that does the same
/// is right again, and one that only the first defines is only right with it.
#[test]
fn wp862_a_pair_by_order_is_asked_of_every_reader() {
    let space = |name: &str| format!("namespace {name} {{ inline int f() {{ return 7; }} }}\n");
    let uses = |name: &str| format!("{}int NAME() {{ return {name}::f(); }}\n", space(name));
    let only = |name: &str| {
        format!("namespace {name} {{ int f(); }}\nint NAME() {{ return {name}::f(); }}\n")
    };
    let both = space("old") + &space("other") + "int NAME() { return old::f() + other::f(); }\n";
    let to_other = both.replace("old::f()", "other::f()");
    let no_name = "what the compiler emits cannot be compared: the front end has no name for the \
                   symbol, and ";
    let elsewhere = Some("another command keeps it or has its new name in the source");
    let undefined = Some("nothing compared defines the symbol");
    let split = Some("two commands do not agree on the name that a symbol has in the image");
    let moves = [uses("old"), uses("other")];
    let third = [uses("old"), uses("third")];
    let calls = [only("old"), only("other")];
    let stays = |text: String| [text.clone(), text + "// changed\n"];
    // The texts of the readers, and why each is refused.
    let cases = [
        (vec![moves.clone()], vec![None]),
        (vec![moves.clone(), stays(uses("other"))], vec![elsewhere, None]),
        (vec![moves.clone(), stays(uses("old"))], vec![elsewhere, None]),
        // The new name is in the source of a reader that is itself refused.
        (vec![moves.clone(), [both, to_other]], vec![elsewhere, Some("")]),
        (vec![moves.clone(), moves.clone()], vec![None, None]),
        (vec![calls.clone()], vec![undefined]),
        (vec![calls.clone(), calls.clone()], vec![undefined, undefined]),
        (vec![calls.clone(), moves.clone()], vec![None, None]),
        (vec![calls, moves.clone(), stays(uses("old"))], vec![elsewhere, elsewhere, None]),
        // One symbol becomes two, also if the texts of one refute its guess.
        (vec![moves.clone(), third.clone()], vec![split, split]),
        (
            vec![moves, third.map(|text| text.replace("third::f(); }", "third::f() + 1; }"))],
            vec![split, split],
        ),
    ];
    for compiler in ["g++", "clang++-19"] {
        for standard in ["-std=c++20", "-std=c++23"] {
            for (n, (texts, expected)) in cases.iter().enumerate() {
                let at = format!("{compiler} {standard} {n}");
                let dir = scratch(&format!("by-order-{compiler}{standard}{n}"));
                let (said, by_order) = files(&dir, [compiler, standard], texts);
                for (n, (said, expected)) in said.iter().zip(expected).enumerate() {
                    match expected {
                        None => assert!(matches!(said, Answer::Same(_)), "{at} {n}: {said:?}"),
                        // Three symbols, of which two are left.
                        Some("") => {
                            assert!(why(said).contains("the symbol"), "{at} {n}: {said:?}");
                        }
                        why if *why == split => {
                            assert!(
                                self::why(said).starts_with(why.unwrap()),
                                "{at} {n}: {said:?}"
                            );
                        }
                        Some(why) => {
                            let Answer::Refused { why: said, first, .. } = said else {
                                panic!("{at} {n}: {said:?}");
                            };
                            assert_eq!(*said, format!("{no_name}{why}"), "{at} {n}");
                            assert_eq!(first.as_deref(), Some("_ZN3old1fEv"), "{at} {n}");
                        }
                    }
                }
                let count = |why| expected.iter().filter(|e| **e == why).count() as u64;
                let refused = [
                    (Rule::Numbers, Some("")),
                    (Rule::Elsewhere, elsewhere),
                    (Rule::Undefined, undefined),
                ];
                let refused = refused.map(|(rule, why)| (rule, count(why)));
                let refused = refused.into_iter().filter(|(_, n)| *n > 0).collect();
                let pairs = 1 + u64::from(expected.contains(&split));
                let commands = by_order.commands.clone();
                assert_eq!(
                    by_order,
                    ByOrder { pairs, refused, commands, ..ByOrder::default() },
                    "{at}"
                );
            }
        }
    }
}

/// WP-862 §2: a line that names a symbol in a form that is not read defines
/// nothing, and the reason and the counts have its directive. One that sets it
/// into a block of the compiler defines it.
#[test]
fn wp862_a_name_in_a_form_not_read_is_named() {
    let merged =
        "#define SET(V) asm(\".data\\n.L_MergedGlobals:\\n.long 3, 10\\n\" V \"\\n.text\");\n";
    let forms = [
        (".symver SYMBOL, f@V1", Some(".symver")),
        (".set SYMBOL, .L_MergedGlobals-.L_other\\n.L_other:", Some(".set")),
        ("SYMBOL = .L_MergedGlobals+4+4", Some("=")),
        (".set SYMBOL, .L_MergedGlobals+4", None),
        (".globl SYMBOL", Some("")),
    ];
    let program = |name: &str, form: &str| {
        let line = form.replace("SYMBOL", &format!("_ZN{}{name}1fEv", name.len()));
        format!(
            "{merged}SET(\".globl shown\\nshown: .long 1\\n{line}\")\n\
             namespace {name} {{ int f(); }}\nint NAME() {{ return {name}::f(); }}\n"
        )
    };
    for compiler in ["g++", "clang++-19"] {
        for (n, (form, named)) in forms.iter().enumerate() {
            let at = format!("{compiler} {form}");
            let dir = scratch(&format!("form-{compiler}{n}"));
            let texts = [[program("old", form), program("other", form)]];
            let (said, by_order) = files(&dir, [compiler, "-std=c++20"], &texts);
            let Some(named) = named else {
                assert!(matches!(said[0], Answer::Same(_)), "{at}: {said:?}");
                assert!(by_order.named_by.is_empty() && by_order.refused.is_empty(), "{at}");
                continue;
            };
            // Clang writes the one form as the other.
            let named = if compiler == "g++" { *named } else { &named.replace('=', ".set") };
            assert_eq!(by_order.refused, [(Rule::Undefined, 1)].into(), "{at}: {said:?}");
            if named.is_empty() {
                assert!(why(&said[0]).ends_with("nothing compared defines the symbol"), "{at}");
                assert_eq!((by_order.named_by.len(), by_order.named_first), (0, None), "{at}");
                continue;
            }
            let reason = format!(
                "nothing compared defines the symbol; `{named}` names it, a form that is not read"
            );
            assert!(why(&said[0]).ends_with(&reason), "{at}: {said:?}");
            assert_eq!(by_order.named_by, [(named.to_owned(), 1)].into(), "{at}");
            let first = by_order.named_first.unwrap();
            assert!(first.ends_with(&format!(".cpp: {named}")), "{at}: {first}");
        }
    }
}

/// WP-862 §2: the first and the last file do not agree on the new name of `g`,
/// and both are refused. What the first shows of `f` is then no answer either
/// for the second, which only calls it.
#[test]
fn wp862_a_reader_of_a_split_name_defines_nothing_for_others() {
    let space = |name: &str, f: &str| format!("namespace {name} {{ inline int {f}; }} }}\n");
    let first = |old: &str, alpha: &str| {
        let both = space(old, "f() { return 7") + &space(alpha, "g() { return 9");
        both + &format!("int NAME() {{ return {old}::f() + {alpha}::g(); }}\n")
    };
    let calls = |old: &str| {
        format!("namespace {old} {{ int f(); }}\nint NAME() {{ return {old}::f(); }}\n")
    };
    let last = |alpha: &str| {
        space(alpha, "g() { return 9") + &format!("int NAME() {{ return {alpha}::g(); }}\n")
    };
    let texts = [
        [first("old", "alpha"), first("other", "beta")],
        [calls("old"), calls("other")],
        [last("alpha"), last("gamma")],
    ];
    let split = "two commands do not agree on the name that a symbol has in the image";
    let undefined = "nothing compared defines the symbol";
    for compiler in ["g++", "clang++-19"] {
        for standard in ["-std=c++20", "-std=c++23"] {
            let dir = scratch(&format!("split-definer-{compiler}{standard}"));
            let (said, by_order) = files(&dir, [compiler, standard], &texts);
            for (said, expected) in said.iter().zip([split, undefined, split]) {
                assert!(why(said).ends_with(expected), "{compiler} {standard}: {said:?}");
            }
            assert_eq!(by_order.refused, [(Rule::Undefined, 1)].into(), "{compiler} {standard}");
        }
    }
}

/// The answers for the files `0.cpp`, `1.cpp` and so on, each compiled alone,
/// with its text before and now. The front end names nothing.
pub(crate) fn files(
    dir: &Path,
    [compiler, standard]: [&str; 2],
    texts: &[[String; 2]],
) -> (Vec<Answer>, ByOrder) {
    let names: Vec<String> = (0..texts.len()).map(|n| format!("{n}.cpp")).collect();
    let mut changed = std::collections::BTreeMap::new();
    let mut observers = Vec::new();
    for ((n, name), [source, image]) in (1..).zip(&names).zip(texts) {
        let own = |text: &str| text.replace("NAME", &format!("own{n}"));
        let path = write(dir, name, &own(source));
        changed.insert(path, own(image).into_bytes());
        observers.push(observer(n, dir, &[compiler, standard, "-O0", name]));
    }
    let (pool, limits) = (Pool::none(), Limits::default());
    let options = Compilers::default();
    let judge =
        Judge::new(dir.join("run"), &observers, &options, pool, limits, 0, &mut |_| {}).unwrap();
    let readers = observers.iter().zip(&names);
    let readers: Vec<_> = readers
        .map(|(observer, name)| Reader { observer, inputs: Some([dir.join(name)].into()) })
        .collect();
    let near = |_: &Observer, _: &BTreeSet<PathBuf>| [dir.to_path_buf()].into();
    let (said, by_order) = judge.compare(&readers, &changed, &near, &|_| Ok(rows(&[]))).unwrap();
    (observers.iter().map(|observer| said[&observer.id].clone()).collect(), by_order)
}
