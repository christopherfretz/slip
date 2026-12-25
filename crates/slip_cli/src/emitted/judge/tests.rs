use std::path::Path;

use slip_exec::process;
use slip_model::keys::KeyKind;

use super::super::names::Entity;
use super::super::tests::{functions, observer, rows, scratch, script, write};
use super::*;

fn why(answer: &Answer) -> &str {
    match answer {
        Answer::Refused { why, .. } => why,
        other => panic!("{other:?}"),
    }
}

/// What is known where no text and none but these symbols changed.
fn known(pairs: &[(&str, &str)]) -> Known {
    Known { texts: Recorded::default(), symbols: rows(pairs) }
}

/// WP-713 §4: only a comparison without a difference is an answer that both
/// are the same, and it says which texts and names changed.
#[test]
fn wp713_an_answer_lists_what_changed() {
    let text = |before: &str, of_function| Text {
        before: before.into(),
        after: "acme::f()".into(),
        of_function,
    };
    let found = |verdict| Comparison {
        verdict,
        entities: 3,
        moved: 2,
        texts: BTreeMap::from([
            (Some("_Z1av".into()), BTreeMap::from([(text("legacy::f()", false), 1)])),
            (
                Some("_Z1bv".into()),
                BTreeMap::from([(text("legacy::f()", false), 2), (text("void f()", true), 1)]),
            ),
        ]),
        type_names: BTreeSet::from([("N6legacy1SE".into(), "N4acme1SE".into())]),
        pairs: BTreeMap::new(),
        trusted: None,
    };
    let settle = |verdict| settle(found(verdict), Same::default());
    let Answer::Same(same) = settle(Verdict::Strings) else { panic!() };
    assert_eq!((same.entities, same.moved, same.type_names.len()), (3, 2, 1));
    let texts = [(text("legacy::f()", false), 3), (text("void f()", true), 1)];
    assert_eq!(same.texts, BTreeMap::from(texts));
    for verdict in [
        Verdict::Differs { first: "acme::f()".into(), why: "one".into(), movers: BTreeSet::new() },
        Verdict::NoAnswer { first: "acme::f()".into(), why: "two".into(), movers: BTreeSet::new() },
    ] {
        let Answer::Refused { why, first, .. } = settle(verdict) else { panic!() };
        assert_eq!(first.as_deref(), Some("acme::f()"));
        assert!(why.starts_with("the compiler emits") || why.starts_with("what the compiler"));
    }
}

fn start(dir: &Path, argv0: &str, options: &Compilers) -> (Result<Judge, String>, Vec<String>) {
    let mut said = Vec::new();
    let judge = Judge::new(
        dir.join("run"),
        &[observer(1, dir, &[argv0, "a.cpp"])],
        options,
        Pool::none(),
        Limits::default(),
        0,
        &mut |line| said.push(line.to_owned()),
    );
    (judge, said)
}

/// WP-713 §7: a command whose compiler is not here stops the run before its
/// work, unless the command line says what to do.
#[test]
fn wp713_a_missing_compiler_stops_the_run_at_its_start() {
    let dir = scratch("missing");
    let refused = start(&dir, "/no/c++", &Compilers::default()).0.unwrap_err();
    for part in ["`/no/c++` (1 commands)", "`--compiler <as written>=", "`--allow-not-compiled="] {
        assert!(refused.contains(part), "{refused}");
    }
    let allowed = |name: &str| Compilers {
        not_compiled: [name.as_bytes().to_vec()].into(),
        ..Compilers::default()
    };
    let (judge, said) = start(&dir, "/no/c++", &allowed("/no/c++"));
    assert!(judge.is_ok());
    assert_eq!(said, ["NOT COMPILED: 1 commands, /no/c++"]);
    let refused = start(&dir, "/no/c++", &allowed("c++")).0.unwrap_err();
    assert_eq!(refused, "no command names the compiler `c++`");
    // One that is here but does not answer is not missing.
    let mute = script(&dir, "mute", "exit 0").display().to_string();
    assert!(start(&dir, &mute, &Compilers::default()).0.unwrap_err().ends_with("`--version`"));
}

/// A script that answers `--version` as a compiler of `family` does.
fn answers(dir: &Path, name: &str, family: &str, version: &str) -> PathBuf {
    let text = match family {
        "gcc" => format!(
            "echo '{name} (Some 1) {version}'\necho 'Copyright (C) 2024 Free Software Foundation, \
             Inc.'\necho 'This is free software; see the source for copying conditions.'"
        ),
        "clang" => format!("echo 'Some clang version {version} (1)'\necho 'Target: some'"),
        _ => format!("echo 'a compiler {version}'"),
    };
    script(dir, name, &text)
}

/// The command line that lets `path` stand in for `argv0`.
fn instead_of(argv0: &str, path: &Path) -> Compilers {
    Compilers {
        named: [(argv0.as_bytes().to_vec(), path.to_owned())].into(),
        ..Compilers::default()
    }
}

/// WP-713 §7: another compiler stands in only with the same major version;
/// the lines name both.
#[test]
fn wp713_another_compiler_has_the_same_major_version() {
    let dir = scratch("major");
    let own = answers(&dir, "own", "gcc", "14.2.0").display().to_string();
    let near = answers(&dir, "near", "gcc", "14.1.0");
    let (judge, said) = start(&dir, &own, &instead_of(&own, &near));
    assert!(judge.is_ok());
    let near = near.display();
    let lines = [
        format!("`{own}` is run as {near} (near (Some 1) 14.1.0)"),
        format!("{own} is own (Some 1) 14.2.0"),
    ];
    assert_eq!(said, lines);
    let far = answers(&dir, "far", "gcc", "13.4.0");
    let mut options = instead_of(&own, &far);
    let refused = start(&dir, &own, &options).0.unwrap_err();
    assert!(refused.contains("another major version"), "{refused}");
    assert!(refused.contains("13.4.0") && refused.contains("14.2.0"), "{refused}");
    // The command line may take it, and the run says so.
    options.not_compiled.insert(own.as_bytes().to_vec());
    let (judge, said) = start(&dir, &own, &options);
    assert!(judge.is_ok());
    let line = format!(
        "COMPILED BY ANOTHER: 1 commands, {own} by {} (far (Some 1) 13.4.0)",
        far.display()
    );
    assert_eq!(said.last(), Some(&line), "{said:?}");
}

/// WP-713 §7: a compiler of another family does not stand in, whatever number
/// it reports. Without the command's own compiler its name says which one it
/// is, and where the name does not, the run says that nobody knows.
#[test]
fn wp713_another_compiler_is_of_the_same_family() {
    let dir = scratch("family");
    let clang = answers(&dir, "own", "clang", "19.1.7").display().to_string();
    let gcc_19 = answers(&dir, "gcc-19", "gcc", "19.1.0");
    let refused = start(&dir, &clang, &instead_of(&clang, &gcc_19)).0.unwrap_err();
    assert!(refused.contains("another compiler than"), "{refused}");
    // Nobody knows this family: the same line is the same compiler.
    let odd = answers(&dir, "odd", "", "1.2.3").display().to_string();
    for (version, marked) in [("1.2.3", false), ("1.2.4", true)] {
        let other = answers(&dir, "odd-too", "", version);
        let (judge, said) = start(&dir, &odd, &instead_of(&odd, &other));
        assert!(judge.is_ok() && said.len() == if marked { 3 } else { 2 }, "{said:?}");
    }

    let clang_19 = answers(&dir, "clang-19", "clang", "19.1.7");
    let gcc_13 = answers(&dir, "gcc-13", "gcc", "13.3.0");
    let there = [("clang", &clang_19), ("gcc 19", &gcc_19), ("gcc 13", &gcc_13)];
    // Those of `there` that pass without a mark, and with one.
    for (written, same, marked) in [
        ("/no/clang++-19", &["clang"][..], &[][..]),
        ("/no/x86_64-linux-gnu-clang-19", &["clang"], &[]),
        ("/no/clang++-18", &[], &[]),
        ("/no/clang++", &[], &["clang"]),
        ("/no/g++-13", &["gcc 13"], &[]),
        ("/no/x86_64-linux-gnu-g++-13.3", &["gcc 13"], &[]),
        ("/no/gcc-19", &["gcc 19"], &[]),
        ("/no/g++", &[], &["gcc 19", "gcc 13"]),
        ("/no/c++", &[], &["clang", "gcc 19", "gcc 13"]),
        ("/no/c++-13", &[], &["clang", "gcc 19", "gcc 13"]),
    ] {
        for (name, other) in there {
            let mut options = instead_of(written, other);
            let (judge, said) = start(&dir, written, &options);
            let at = format!("{written} by {name}: {said:?}");
            let mark = |said: &[String]| said.iter().any(|l| l.starts_with("COMPILED BY ANOTHER"));
            assert_eq!(judge.is_ok(), same.contains(&name) || marked.contains(&name), "{at}");
            assert_eq!(mark(&said), marked.contains(&name), "{at}");
            if let Err(why) = judge {
                let option = format!("`--allow-not-compiled={written}` takes it");
                assert!(why.contains("the name says another") && why.ends_with(&option), "{why}");
                options.not_compiled.insert(written.as_bytes().to_vec());
                let (judge, said) = start(&dir, written, &options);
                assert!(judge.is_ok() && mark(&said), "{at}, then {said:?}");
            }
        }
    }
}

/// WP-713 §5: a compile of the image that takes the precompiled header of the
/// source never reads the header that the image changes, and is no answer. The
/// twin has a precompiled header of a file that no image changes.
#[test]
fn wp713_a_compile_that_takes_a_precompiled_header_is_refused() {
    let gccs = ["g++-13", "g++-14", "g++"];
    let there = |name: &&str| find_program(name.as_ref(), Path::new("/")).is_some();
    for compiler in gccs.iter().filter(|name| there(name)) {
        for standard in ["-std=c++20", "-std=c++23"] {
            let at = format!("{compiler} {standard}");
            let dir = scratch(&format!("precompiled-{compiler}{standard}"));
            let text = "namespace legacy { inline int f() { return 1; } }\n";
            let changed = write(&dir, "all.h", &format!("#pragma once\n{text}"));
            let kept = write(&dir, "kept.h", "#pragma once\ninline int k() { return 1; }\n");
            let main = "#include PCH\n#ifdef OWN\n#include \"all.h\"\n#endif\nint g() { return legacy::f(); }\n";
            let main = write(&dir, "a.cpp", main);
            for name in ["all.h", "kept.h"] {
                fs::create_dir_all(dir.join("pch")).unwrap();
                let mut build = process::command(compiler);
                build.args([standard, "-O1", "-x", "c++-header", "-o"]);
                build.arg(dir.join(format!("pch/{name}.gch"))).arg(dir.join(name));
                assert!(build.status().unwrap().success(), "{at}");
            }
            let answer = |header: &str, own: &str, value: u8| {
                let define = format!("-DPCH=<{header}>");
                let argv = [compiler, standard, "-O1", &define, own, "-Ipch", "-I.", "a.cpp"];
                let reader = observer(1, &dir, &argv);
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
                let read = [main.clone(), changed.clone(), kept.clone()].into();
                let readers = [Reader { observer: &reader, inputs: Some(read) }];
                let image = format!(
                    "#pragma once\nnamespace acme {{ inline int f() {{ return {value}; }} }}\n\
                     namespace legacy = acme;\n"
                );
                let changed = [(changed.clone(), image.into_bytes())].into();
                let near = |_: &Observer, _: &BTreeSet<PathBuf>| [dir.to_path_buf()].into();
                let map =
                    |_: &Observer, _: &BTreeSet<PathBuf>| Ok(functions(&["legacy::f()"], &["g()"]));
                let said =
                    judge.compare(&readers, &changed, &near, &map, &|_| Ok(known(&[]))).unwrap();
                said[&reader.id].clone()
            };
            for value in [1, 2] {
                let said = answer("all.h", "-UOWN", value);
                let why = why(&said);
                let begin = format!("the compile of the image did not read {}", changed.display());
                assert!(why.starts_with(&begin), "{at}: {why}");
                assert!(why.contains("precompiled header pch/all.h.gch instead"), "{at}: {why}");
            }
            let same = answer("kept.h", "-DOWN", 1);
            assert!(matches!(same, Answer::Same(_)), "{at}: {same:?}");
            let said = answer("kept.h", "-DOWN", 2);
            assert!(why(&said).starts_with("the compiler emits something else"), "{at}: {said:?}");
        }
    }
}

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
    let mut judge = Judge::new(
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
    // Only the third is told of files that its front end did not read.
    let map = |reader: &Observer, more: &BTreeSet<PathBuf>| {
        assert_eq!(more.contains(&header), reader.id == Digest([3; 32]), "{more:?}");
        Ok(functions(&["legacy::f()"], &["g()"]))
    };
    let ask = |judge: &Judge, readers: &[Reader<'_>], text: &str| {
        let changed = [(header.clone(), text.as_bytes().to_vec())].into();
        let near = |_: &Observer, _: &BTreeSet<PathBuf>| [dir.to_path_buf()].into();
        judge.compare(readers, &changed, &near, &map, &|_| Ok(known(&[]))).unwrap()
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

    let name = (b"clang++-19".to_vec(), None);
    judge.compilers.insert(name, Found::Missing);
    let said = ask(&judge, &readers, &both(1));
    let not_compiled = Answer::NotCompiled { compiler: "clang++-19".into() };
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
                let map = |_: &Observer, _: &BTreeSet<PathBuf>| Ok(functions(&[], &[]));
                let rows = |reader: &Observer| {
                    let space = if reader.id == Digest([1; 32]) { a } else { b };
                    let now = format!("_ZN{}{space}1fEi", space.len());
                    if rows {
                        Ok(known(&[("_ZN6legacy1fEi", &now)]))
                    } else {
                        Err("no rows".into())
                    }
                };
                let said = judge.compare(&asked, &changed.into(), &near, &map, &rows).unwrap();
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
    let stay = ["legacy::S", "which(legacy::S*)", "which(void*)", "f()"];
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
                let map = |_: &Observer, _: &BTreeSet<PathBuf>| Ok(functions(&[], &stay));
                let said =
                    judge.compare(&readers, &changed, &near, &map, &|_| Ok(known(&[]))).unwrap();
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
    let entity = |display: &'static str, kind, moved| {
        let path = display.split('(').next().unwrap();
        Entity { kind, path, display, moved }
    };
    let names = || {
        let moved = ["legacy::Arg", "legacy::Text"].map(|n| entity(n, KeyKind::Class, true));
        let stay = [
            entity("legacy::h(V)", KeyKind::FunctionTemplate, false),
            entity("f(Arg)", KeyKind::Function, false),
            entity("main()", KeyKind::Function, false),
        ];
        Moved::new("legacy", "acme", moved.into_iter().chain(stay))
    };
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
                let map = |_: &Observer, _: &BTreeSet<PathBuf>| Ok(names());
                let said = judge
                    .compare(&readers, &changed, &near, &map, &|_| Ok(known(&symbols)))
                    .unwrap();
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
            let map = |_: &Observer, more: &BTreeSet<PathBuf>| {
                assert!(more.contains(&second), "{more:?}");
                Ok(functions(&["legacy::f()", "legacy::h()"], &["g()"]))
            };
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
                judge.compare(&readers, &changed, &near, &map, &|_| Ok(known(&[]))).unwrap()
                    [&reader.id]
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
    let map = |_: &Observer, _: &BTreeSet<PathBuf>| Ok(functions(&[], &[]));
    let said = judge.compare(&readers, &changed, &near, &map, &|_| Ok(known(symbols))).unwrap();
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

/// WP-713 §7: the front end does not know what a script stands for, so its
/// command has no answer.
#[test]
fn wp713_a_command_that_is_not_known_to_be_a_compiler_is_refused() {
    let dir = scratch("unknown");
    let own = script(&dir, "wrapper", "exec g++ \"$@\"").display().to_string();
    let text = "int f() { return 7; }\n";
    let image = format!("{text}// changed\n");
    for standard in ["-std=c++20", "-std=c++23"] {
        let answer = |program: &str| {
            let argv = [program, standard, "a.cpp"];
            by_hand(&dir, &argv, &Compilers::default(), [text, &image], &[])
        };
        assert_eq!(why(&answer(&own)), format!("`{own}` is not known to be a compiler"));
        assert!(matches!(answer("g++"), Answer::Same(_)));
    }
}

/// WP-713 §2: `h` moves, and its name holds the lambda in `k`, for which the
/// front end gives no name. In the wrong image `k` moves too, and `g` is there
/// another function: 1 and not 7. Neither image has an answer.
#[test]
fn wp713_a_name_that_holds_a_lambda_has_no_place() {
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
                let Answer::Refused { why, first, .. } = &said else { panic!("{at}: {said:?}") };
                let first = first.as_deref().unwrap();
                // Without inlining the wrong image also lacks the `g` of the source.
                if image == &wrong && first == "_Z1gi" {
                    let other = "the symbol is in one text only";
                    assert!(why.contains(other), "{at}: {why}");
                    continue;
                }
                assert!(why.ends_with("the front end has no name for the symbol"), "{at}: {why}");
                assert!(first.starts_with("_ZN4acme1hI"), "{at}: {first}");
            }
        }
    }
}

/// WP-713 §2: a vtable, a VTT, the typeinfo and the name of a class that moves
/// have the front end's names, and are compared like any other object. A class
/// that is another one in the image differs in one of them. A
/// limit: a thunk and a construction vtable have no name.
#[test]
fn wp713_the_tables_of_a_class_are_compared() {
    let bases = "struct A { virtual int a() { return 1; } virtual ~A() {} };
struct B { virtual int b() { return 2; } };
struct M : virtual B {};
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
                // KNOWN LOSS: these images are right. Clang needs no table of
                // the second at `-O2`.
                let thunk = class.replace("int s", "int b() override { return 5; } int s");
                let base = class.replace("A, B", "A, M");
                for right in [thunk, base] {
                    let held = answer(&right, &right);
                    if right.contains("M ") && (compiler, level) == ("clang++-19", "-O2") {
                        assert!(matches!(held, Answer::Same(_)), "{at}: {held:?}");
                    } else {
                        assert!(
                            why(&held).ends_with("has no name for the symbol"),
                            "{at}: {held:?}"
                        );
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
