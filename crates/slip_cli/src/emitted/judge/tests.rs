use std::path::Path;

use slip_model::keys::KeyKind;

use super::super::names::Entity;
use super::super::tests::{functions, observer, scratch, script, write};
use super::*;

fn found(verdict: Verdict, unexplained: &[(&str, &str)]) -> Comparison {
    let pairs = unexplained.iter().map(|(a, b)| ((*a).to_owned(), (*b).to_owned()));
    Comparison {
        verdict,
        entities: 3,
        moved: 2,
        texts: BTreeMap::new(),
        unexplained: pairs.map(|pair| (pair, Changed::default())).collect(),
    }
}

fn why(answer: &Answer) -> &str {
    match answer {
        Answer::Refused { why, .. } => why,
        other => panic!("{other:?}"),
    }
}

/// WP-713 §4: changed texts that the entity map does not explain pass only
/// with as many accepted changes of a stringised argument, and nothing else
/// does.
#[test]
fn wp713_texts_need_as_many_changes_that_verify_accepted() {
    let pairs = [("legacy::f(1)", "::acme::f(1)"), ("legacy::g(1)", "::acme::g(1)")];
    let settle = |verdict, n| settle(found(verdict, &pairs), n, Same::default());
    let Answer::Same(same) = settle(Verdict::Strings, 2) else { panic!() };
    assert_eq!((same.entities, same.moved, same.unpaired.len(), same.texts.len()), (3, 2, 2, 0));
    assert_eq!(settle(Verdict::Strings, 3), Answer::Same(same));
    assert_eq!(
        why(&settle(Verdict::Strings, 1)),
        "only string constants changed, 2 of them: \"legacy::f(1)\" -> \"::acme::f(1)\"; \
         verify accepted 1 changes of a stringised argument"
    );
    for verdict in [
        Verdict::Differs { first: "acme::f()".into(), why: "one".into(), movers: BTreeSet::new() },
        Verdict::NoAnswer { first: "acme::f()".into(), why: "two".into() },
    ] {
        let Answer::Refused { why, first, .. } = settle(verdict, 9) else { panic!() };
        assert_eq!(first.as_deref(), Some("acme::f()"));
        assert!(why.starts_with("the compiler emits") || why.starts_with("what the compiler"));
    }
}

/// The start of a run for one command on the compiler `argv0`.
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

/// WP-713 §7: another compiler stands in only with the same major version;
/// the lines name both.
#[test]
fn wp713_another_compiler_has_the_same_major_version() {
    let dir = scratch("major");
    let of =
        |name: &str, version: &str| script(&dir, name, &format!("echo 'a compiler {version}'"));
    let own = of("own", "14.2.0").display().to_string();
    let named = |argv0: &str, path: &Path| Compilers {
        named: [(argv0.as_bytes().to_vec(), path.to_owned())].into(),
        ..Compilers::default()
    };
    let near = of("near", "14.1.0");
    let (judge, said) = start(&dir, &own, &named(&own, &near));
    assert!(judge.is_ok());
    let near = near.display();
    let lines = [
        format!("`{own}` is run as {near} (a compiler 14.1.0)"),
        format!("{own} is a compiler 14.2.0"),
    ];
    assert_eq!(said, lines);
    let far = of("far", "13.4.0");
    let mut options = named(&own, &far);
    let refused = start(&dir, &own, &options).0.unwrap_err();
    assert!(refused.contains("another major version"), "{refused}");
    assert!(refused.contains("13.4.0") && refused.contains("14.2.0"), "{refused}");
    options.not_compiled.insert(own.as_bytes().to_vec());
    assert!(start(&dir, &own, &options).0.is_ok());
    // Without a compiler of its own there is nothing to hold it against.
    let (judge, said) = start(&dir, "/no/c++", &named("/no/c++", &far));
    assert!(judge.is_ok() && said.len() == 1, "{said:?}");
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
        judge.compare(readers, &changed, &near, &map, &|_| 0).unwrap()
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
            ("g++", [" which(legacy::S*)` became `", " which(void*)`"]),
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
                let said = judge.compare(&readers, &changed, &near, &map, &|_| 0).unwrap();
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
                let said = judge.compare(&readers, &changed, &near, &map, &|_| 0).unwrap();
                said[&reader.id].clone()
            };
            let same = answer(&right);
            assert!(matches!(same, Answer::Same(_)), "{at}: {same:?}");
            let said = answer(&wrong);
            if gcc {
                let Answer::Refused { why, first, .. } = &said else { panic!("{at}: {said:?}") };
                // `h` calls the constructor in the source, and returns 9 in the image.
                assert_eq!(first.as_deref(), Some("acme::Text::Text(){C2}"), "{at}");
                assert!(why.ends_with("only the source emits it"), "{at}: {why}");
            } else {
                assert!(matches!(said, Answer::Same(_)), "{at}: {said:?}");
            }
        }
    }
}

/// The header of `with_slots`.
#[cfg(target_arch = "x86_64")]
const SLOTS: &str = "namespace legacy { extern int v0, v1, v2, v3, v4, v5, v6, v7, v8; }\n";
#[cfg(target_arch = "x86_64")]
const BOTH: &str = "use(&legacy::v7); use(&legacy::v8);";

/// A program for which g++ keeps the addresses of `v7` and `v8` on the stack.
#[cfg(target_arch = "x86_64")]
fn with_slots(last: &str) -> String {
    let each = (0..7).fold(String::new(), |all, n| all + &format!("use(&legacy::v{n}); "));
    format!(
        "#include \"v.h\"\nvoid use(int *);\nbool more();
void f() {{ if (more()) {{ {each}{BOTH} }} {each}{last} }}\n"
    )
}

/// What moves in it.
#[cfg(target_arch = "x86_64")]
fn in_slots() -> Moved {
    let names = (0..9).map(|n| &*format!("legacy::v{n}").leak());
    let entity = |name: &'static str| Entity {
        kind: KeyKind::Variable,
        path: name,
        display: name,
        moved: true,
    };
    Moved::new("legacy", "acme", names.map(entity))
}

/// WP-713 §3: g++ keeps the addresses of `v7` and `v8` on the stack, ordered by
/// their names. The judge has both sides compiled again for the names of the
/// slots, and only a right image is confirmed by them. Where there are no names
/// the right image is refused too, and the reason says why there are none: a
/// g++ of a version that no test knows, which is not asked for them, one that
/// does not compile with the names, and one that writes another program then.
#[cfg(target_arch = "x86_64")]
#[test]
fn wp713_a_place_on_the_stack_is_judged_by_a_second_compile() {
    use super::super::tests::known_gccs;

    let (both, program, header) = (BOTH, with_slots, SLOTS);
    let wrong = [
        "use(&legacy::v8); use(&legacy::v7);",
        "use(&legacy::v7); use(&legacy::v7);",
        "use(&legacy::v7); use(&legacy::v8 + 1);",
    ];
    let mut exchanged = 0;
    for compiler in known_gccs() {
        for standard in ["-std=c++17", "-std=c++23"] {
            let at = format!("{compiler} {standard}");
            let dir = scratch(&format!("slots-{compiler}{standard}"));
            let read = write(&dir, "v.h", header);
            let main = write(&dir, "a.cpp", &program(both));
            let reader = observer(1, &dir, &[compiler, standard, "-O2", "-fPIC", "a.cpp"]);
            let judge = |options: &Compilers, run: &str| {
                let own = std::slice::from_ref(&reader);
                let (pool, limits) = (Pool::none(), Limits::default());
                Judge::new(dir.join(run), own, options, pool, limits, 0, &mut |_| ()).unwrap()
            };
            let answer = |judge: &Judge, last: &str| {
                let of = |text: &str| text.replace("legacy", "acme").into_bytes();
                let changed =
                    [(main.clone(), of(&program(last))), (read.clone(), of(header))].into();
                let inputs = Some([main.clone(), read.clone()].into());
                let readers = [Reader { observer: &reader, inputs }];
                let near = |_: &Observer, _: &BTreeSet<PathBuf>| [dir.to_path_buf()].into();
                let map = |_: &Observer, _: &BTreeSet<PathBuf>| Ok(in_slots());
                let said = judge.compare(&readers, &changed, &near, &map, &|_| 0).unwrap();
                said[&reader.id].clone()
            };
            let known = judge(&Compilers::default(), "known");
            let same = answer(&known, both);
            assert!(matches!(same, Answer::Same(_)), "{at}: {same:?}");
            let again = known.again();
            // Some g++ may order the two alike.
            let asked = again != Again::default();
            if asked {
                exchanged += 1;
                assert_eq!((again.commands.len(), again.compiles), (1, 2), "{at}");
                assert!(again.cpu > 0.0 && again.cpu < 60.0, "{at}: {again:?}");
            }
            for last in wrong {
                let said = answer(&known, last);
                assert!(why(&said).starts_with("the compiler emits something else"), "{at}");
            }
            // The source is of the cache now.
            assert!(known.again().compiles <= 5, "{at}: {:?}", known.again());

            for (run, version, named, unread, compiles) in [
                ("version", "16.1.0", "", "the stack slots of g++ 16.1.0 are not read", 0),
                ("fails", "13.3.0", "exit 1", "are not read: the second compile: ", 1),
                ("other", "13.3.0", "set -- \"$@\" -O1", "with their names the text is another", 1),
            ] {
                let text = format!(
                    "case \"$*\" in --version) echo 'g++ (GCC) {version}'; exit;; \
                     *-fverbose-asm*) {named};; esac\nexec {compiler} \"$@\""
                );
                let program = script(&dir, &format!("{run}.sh"), &text);
                let given = || compiler.as_bytes().to_vec();
                let options = Compilers {
                    named: [(given(), program)].into(),
                    not_compiled: [given()].into(),
                };
                let judge = judge(&options, run);
                let said = answer(&judge, both);
                assert_eq!(matches!(said, Answer::Same(_)), !asked, "{at} {run}: {said:?}");
                assert_eq!(judge.again().compiles, if asked { compiles } else { 0 }, "{at} {run}");
                if asked {
                    let why = why(&said);
                    assert!(why.starts_with("the compiler emits something else: `"), "{at}: {why}");
                    assert!(why.contains(unread), "{at} {run}: {why}");
                }
            }
        }
    }
    assert!(exchanged > 0, "no g++ here exchanges the slots");
}

/// WP-713 §3: a run says what the names of its slots took: the commands, each
/// compile that was no answer of the cache, and the sum of their time. Here a
/// second compile takes 100 s more than it does. A reader that has no slot is
/// not compiled for them.
#[cfg(target_arch = "x86_64")]
#[test]
fn wp713_what_the_names_of_slots_took_is_counted() {
    let mut counted = 0;
    for compiler in super::super::tests::known_gccs() {
        let dir = scratch(&format!("counted-{compiler}"));
        let text = format!(
            "case \"$*\" in *-fverbose-asm*) echo '# more 99.00 1.00' >&2;; esac\nexec {compiler} \"$@\""
        );
        let program = script(&dir, "gcc.sh", &text);
        let header = write(&dir, "v.h", SLOTS);
        let texts = [
            ("a.cpp", with_slots(BOTH)),
            ("b.cpp", with_slots(BOTH) + "int b;\n"),
            ("c.cpp", "#include \"v.h\"\nint c() { return legacy::v0; }\n".to_owned()),
        ];
        let readers = [1, 2, 3].map(|n| {
            let (name, text) = &texts[usize::from(n) - 1];
            let main = write(&dir, name, text);
            let argv = [compiler, "-std=c++23", "-O2", "-fPIC", *name];
            (observer(n, &dir, &argv), main, text)
        });
        let own = readers.each_ref().map(|r| r.0.clone());
        let named = [(compiler.as_bytes().to_vec(), program)].into();
        let options = Compilers { named, ..Compilers::default() };
        let (pool, limits) = (Pool::none(), Limits::default());
        let judge = Judge::new(dir.join("run"), &own, &options, pool, limits, 0, &mut |_| ());
        let judge = judge.unwrap();
        let ask = |n: usize| {
            let (observer, main, text) = &readers[n];
            let of = |text: &str| text.replace("legacy", "acme").into_bytes();
            let changed = [(main.clone(), of(text)), (header.clone(), of(SLOTS))].into();
            let inputs = Some([main.clone(), header.clone()].into());
            let near = |_: &Observer, _: &BTreeSet<PathBuf>| [dir.to_path_buf()].into();
            let map = |_: &Observer, _: &BTreeSet<PathBuf>| Ok(in_slots());
            let reader = [Reader { observer, inputs }];
            let said = judge.compare(&reader, &changed, &near, &map, &|_| 0).unwrap();
            assert!(matches!(said[&observer.id], Answer::Same(_)), "{compiler}: {said:?}");
            judge.again()
        };
        assert_eq!(ask(2), Again::default(), "{compiler}: no slot");
        if ask(0) == Again::default() {
            continue; // This g++ orders the two alike.
        }
        counted += 1;
        for (reader, commands, compiles) in [(0, 1, 2), (1, 2, 4), (0, 2, 4), (2, 2, 4)] {
            let again = ask(reader);
            assert_eq!((again.commands.len(), again.compiles), (commands, compiles), "{compiler}");
            let more = again.cpu - 100.0 * f64::from(u32::try_from(compiles).unwrap());
            assert!(more > 0.0 && more < 60.0, "{compiler}: {again:?}");
        }
    }
    assert!(counted > 0, "no g++ here exchanges the slots");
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
                judge.compare(&readers, &changed, &near, &map, &|_| 0).unwrap()[&reader.id].clone()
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
