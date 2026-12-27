//! What the comparison of the emitted code cannot take for granted
//! (`spec/landed/migrate/WP-713.md` §5, §7 and §8): commands that the front
//! end does not take, another compiler than the command's own, options that
//! write files, and precompiled headers.

use super::emitted_images::{ABSENT, Compiler, Left, RIGHT, clang, gccs};
use super::wp438_judge::run_text;
use super::wp463_ladders::rows;
use super::wp584_compilers::{code_at, published};
use super::*;

const LADDERS: [&str; 2] = ["--site-ladders", "--judged-control"];
const STANDARDS: [&str; 2] = ["c++20", "c++23"];

/// A program whose database is written word by word.
struct Program<'a> {
    main: &'a str,
    extra: &'a [(&'a str, &'a str)],
    /// The commands: the program, the words after the standard, the file.
    commands: &'a [(&'a str, &'a [&'a str], &'a str)],
}

impl Program<'_> {
    /// `before` gets the directory of the sources, `options` too.
    fn run(
        &self,
        root: &Path,
        (mode, standard): (&str, &str),
        options: impl Fn(&Path) -> Vec<String>,
        before: impl Fn(&Path),
    ) -> Left {
        let options = options(&root.join("src"));
        let options: Vec<&str> =
            std::iter::once(mode).chain(options.iter().map(String::as_str)).collect();
        let (code, said) =
            run_text(root, "40", self.main, "", self.extra, (&options, standard), |db| {
                let src = root.join("src");
                before(&src);
                let row = |(program, words, file): &(&str, &[&str], &str)| {
                    let standard = format!("-std={standard}");
                    let words = [&[*program, &standard], *words, &["-c", file]].concat();
                    let src = src.display();
                    let words = words.iter().map(|w| format!("\"{w}\"")).collect::<Vec<_>>();
                    format!(
                        "{{\"directory\":\"{src}\",\"file\":\"{file}\",\"arguments\":[{}]}}",
                        words.join(",")
                    )
                };
                let rows: Vec<_> = self.commands.iter().map(row).collect();
                fs::write(db, format!("[{}]\n", rows.join(",\n"))).unwrap();
            });
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        let summary = fs::read(root.join("summary.json")).ok();
        Left { code, said, patch, summary: summary.map(|s| json::parse(&s).unwrap()) }
    }
}

fn nothing(_: &Path) -> Vec<String> {
    Vec::new()
}

/// The directory of a test, and what its messages begin with.
fn place(tag: &str, compiler: &Compiler, standard: &str, mode: &str) -> case_scratch::Scratch {
    test_root(&format!("wp713-{tag}-{}-{standard}{mode}", compiler.name))
}

/// The program returns `values`, built from the source and from the image.
fn returns(
    root: &Path,
    compiler: &Compiler,
    standard: &str,
    define: Option<&str>,
    values: [i32; 2],
) {
    for (file, value) in [root.join("src/m.cpp"), published(root)].iter().zip(values) {
        let mut build = (compiler.build)();
        build.args(define);
        let code = code_at(standard, root, build, file);
        assert_eq!(code, Some(value), "{}: {}", compiler.name, file.display());
    }
}

const PICK: &str = "namespace acme { template <class T> int pick(T *) { return 50; } }
namespace legacy { struct S { int v; }; }
int pick(void *) { return 7; }
legacy::S s;
#ifdef OTHER
int main() { return pick(&s); }
#else
int main() { return 7; }
#endif
";

/// §8: the front end does not take the option of the second command, and the
/// image changes the value of its program, 7 to 50. Its compiler reads the
/// changed file, so nothing is published without the option for that reader,
/// and with it the output, the summary and the patch name it.
#[test]
fn wp713_a_command_outside_the_front_end_holds_what_it_reads() {
    let mut compilers = gccs("a command that the front end does not take");
    compilers.push(clang());
    for compiler in &compilers {
        let path = compiler.path.to_str().unwrap();
        let program = Program {
            main: PICK,
            extra: &[],
            commands: &[
                (path, &["-O2"], "m.cpp"),
                (path, &["-O2", "-DOTHER", "-fprofile-generate"], "m.cpp"),
            ],
        };
        for standard in STANDARDS {
            for mode in LADDERS {
                let root = place("outside", compiler, standard, mode);
                let left = program.run(&root, (mode, standard), nothing, |_| {});
                let main = root.join("src/m.cpp").display().to_string();
                let at = format!("{}: {}", root.display(), left.said);
                assert_eq!(left.patch, "", "{at}");
                let line = left.said.lines().find(|l| l.starts_with("not confirmed "));
                let line = line.unwrap_or_else(|| panic!("{at}"));
                let why = format!(
                    "not confirmed {main}: the front end does not take this command of {path}, \
                     whose compiler reads {main}, which the image changes; nothing is published, \
                     --publish-unconfirmed="
                );
                let rest = line.strip_prefix(&why).unwrap_or_else(|| panic!("{line}"));
                let id = rest.strip_suffix(" publishes it as it is").unwrap().to_owned();
                // Two commands compile the file, so the option names the one.
                assert_eq!(id.len(), 64, "{line}");
                let outside = left.summary().get("not_taken_by_the_front_end").unwrap();
                assert_eq!(get_u64(outside, "commands"), Some(1), "{outside:?}");
                assert_eq!(get_u64(outside, "processes"), Some(1), "{outside:?}");
                let [read] = rows(outside, "read_changed") else { panic!("{outside:?}") };
                for (key, value) in [("observer", &id), ("main", &main), ("file", &main)] {
                    assert_eq!(get_str(read, key), Some(value.as_str()), "{read:?}");
                }
                assert_eq!(read.get("released"), Some(&Value::Bool(false)), "{read:?}");

                let root = place("outside-released", compiler, standard, mode);
                let own = |src: &Path| {
                    // The identity has the directory in it: the run without the
                    // option says it.
                    let left =
                        program.run(src.parent().unwrap(), (mode, standard), nothing, |_| {});
                    let (_, id) = left.said.split_once("--publish-unconfirmed=").unwrap();
                    let id = id.split_once(' ').unwrap().0;
                    fs::remove_dir_all(src.parent().unwrap().join("store")).unwrap();
                    vec![format!("--publish-unconfirmed={id}")]
                };
                let left = program.run(&root, (mode, standard), own, |_| {});
                let main = root.join("src/m.cpp").display().to_string();
                assert_eq!(left.code, 5, "{}", left.said);
                let line = format!("NOT CONFIRMED: 1 commands, {main}\n");
                assert!(
                    left.patch.starts_with(&line) && left.said.contains(&line),
                    "{}",
                    left.said
                );
                assert_eq!(rows(left.summary(), "not_confirmed").len(), 1);
                // KNOWN WRONG by that option.
                returns(&root, compiler, standard, None, [7, 7]);
                returns(&root, compiler, standard, Some("-DOTHER"), [7, 50]);
            }
        }
    }
}

/// §8, the right twin: a command that reads no changed file holds nothing, in
/// assembler as in C++, and the run ends as if it were not there. The C++ file
/// is not an owned one: the run refuses one that no other command reads.
#[test]
fn wp713_a_command_outside_the_front_end_that_reads_no_change_is_harmless() {
    let extra = [
        ("fast.S", "#include \"fast.h\"\n"),
        ("fast.h", "#define FAST 1\n"),
        ("../other.cpp", "#include \"src/fast.h\"\nint other() { return FAST; }\n"),
    ];
    let mut compilers = gccs("an assembler file");
    compilers.push(clang());
    for compiler in &compilers {
        let path = compiler.path.to_str().unwrap();
        let program = Program {
            main: RIGHT,
            extra: &extra,
            commands: &[
                (path, &["-O2"], "m.cpp"),
                (path, &["-O2"], "fast.S"),
                (path, &["-O2", "-fprofile-generate"], "../other.cpp"),
            ],
        };
        for standard in STANDARDS {
            for mode in LADDERS {
                let root = place("outside-harmless", compiler, standard, mode);
                let left = program.run(&root, (mode, standard), nothing, |_| {});
                assert_eq!(left.code, 0, "{}", left.said);
                assert!(left.patch.starts_with("---"), "{}", left.patch);
                let line = "the front end does not take 2 command(s) of the database: the \
                            compiler says of 2 which files it reads, not of 0; 2 process(es), ";
                assert!(left.said.contains(line), "{}", left.said);
                let outside = left.summary().get("not_taken_by_the_front_end").unwrap();
                for list in ["read_changed", "not_asked"] {
                    assert!(rows(outside, list).is_empty(), "{outside:?}");
                }
                returns(&root, compiler, standard, None, [7, 7]);
            }
        }
    }
}

/// §8: commands of a program that does not say what they read hold every image,
/// with one refusal and one option for all of them, which the run then names.
#[test]
fn wp713_commands_that_cannot_be_asked_are_released_by_their_program() {
    let extra = [("one.asm", "; one\n"), ("two.asm", "; two\n")];
    for standard in STANDARDS {
        for mode in LADDERS {
            let path = clang().path;
            let path = path.to_str().unwrap();
            // A program that is there and is no compiler that anybody knows.
            let words: &[&str] = &["-f", "elf64"];
            let program = Program {
                main: RIGHT,
                extra: &extra,
                commands: &[
                    (path, &["-O2"], "m.cpp"),
                    ("ld", words, "one.asm"),
                    ("ld", words, "two.asm"),
                ],
            };
            let root = place("silent", &clang(), standard, mode);
            let left = program.run(&root, (mode, standard), nothing, |_| {});
            assert_eq!(left.patch, "", "{}", left.said);
            let one = root.join("src/one.asm").display().to_string();
            let begin = format!(
                "not confirmed 2 command(s) of ld, which the front end does not take: it is not \
                 known what files they read, first {one}: not asked: "
            );
            let line = left.said.lines().find(|l| l.starts_with("not confirmed "));
            let line = line.unwrap_or_else(|| panic!("{}", left.said));
            let end = " is neither a GCC nor a clang; nothing is published. Build first what the \
                       commands need, or --allow-not-asked=ld publishes without their answer";
            assert!(line.starts_with(&begin) && line.ends_with(end), "{line}");
            let outside = left.summary().get("not_taken_by_the_front_end").unwrap();
            assert_eq!(get_u64(outside, "processes"), Some(0), "{outside:?}");
            let [group] = rows(outside, "not_asked") else { panic!("{outside:?}") };
            assert_eq!(get_u64(group, "commands"), Some(2), "{group:?}");
            assert_eq!(rows(group, "mains").len(), 2, "{group:?}");

            let root = place("silent-released", &clang(), standard, mode);
            let allow = |_: &Path| vec!["--allow-not-asked=ld".to_owned()];
            let left = program.run(&root, (mode, standard), allow, |_| {});
            assert_eq!(left.code, 5, "{}", left.said);
            let line = "NOT CONFIRMED: 2 commands, ld, which does not say what files they read";
            assert!(left.patch.starts_with(&format!("{line}\n")), "{}", left.patch);
            assert!(left.said.contains(line), "{}", left.said);
            let listed = [Value::Str(line.into())];
            assert_eq!(rows(left.summary(), "not_confirmed"), listed);
            let outside = left.summary().get("not_taken_by_the_front_end").unwrap();
            let [group] = rows(outside, "not_asked") else { panic!("{outside:?}") };
            assert_eq!(group.get("released"), Some(&Value::Bool(true)), "{group:?}");
        }
    }
    // The option is for a program that has such commands.
    let path = clang().path;
    let program = Program {
        main: RIGHT,
        extra: &[],
        commands: &[(path.to_str().unwrap(), &["-O2"], "m.cpp")],
    };
    let root = place("silent-none", &clang(), "c++20", "");
    let allow = |_: &Path| vec!["--allow-not-asked=ld".to_owned()];
    let left = program.run(&root, (LADDERS[0], "c++20"), allow, |_| {});
    assert_eq!((left.code, left.patch.as_str()), (3, ""), "{}", left.said);
    let why = "--allow-not-asked: the front end takes every command of `ld`";
    assert!(left.said.contains(why), "{}", left.said);
}

/// §8: `--allow-not-asked` is for the commands that do not say what they read.
/// One of the same compiler that does say it, and reads the changed file, holds
/// the image all the same, until its own identity is named; then the two are
/// listed each for what it is.
#[test]
fn wp713_a_command_that_says_what_it_reads_is_not_released_with_the_silent_ones() {
    let mut compilers = gccs("commands of one compiler, one of them silent");
    compilers.push(clang());
    for compiler in &compilers {
        let path = compiler.path.to_str().unwrap();
        let program = Program {
            main: PICK,
            // The compiler finds no such file, so it lists nothing.
            extra: &[("bad.S", "#include \"missing.h\"\n")],
            commands: &[
                (path, &["-O2"], "m.cpp"),
                (path, &["-O2", "-DOTHER", "-fprofile-generate"], "m.cpp"),
                (path, &["-O2"], "bad.S"),
            ],
        };
        for (standard, mode) in STANDARDS.into_iter().zip(LADDERS) {
            let root = place("one-silent", compiler, standard, mode);
            let allowed = format!("--allow-not-asked={path}");
            let left = program.run(&root, (mode, standard), |_| vec![allowed.clone()], |_| {});
            assert_eq!(left.patch, "", "{}", left.said);
            let main = root.join("src/m.cpp").display().to_string();
            let refused: Vec<_> =
                left.said.lines().filter(|l| l.starts_with("not confirmed ")).collect();
            let why = format!(
                "not confirmed {main}: the front end does not take this command of {path}, whose \
                 compiler reads {main}, which the image changes; nothing is published, \
                 --publish-unconfirmed="
            );
            let [line] = refused[..] else { panic!("{}", left.said) };
            let id = line.strip_prefix(&why).unwrap_or_else(|| panic!("{line}"));
            let id = id.strip_suffix(" publishes it as it is").unwrap();
            let outside = left.summary().get("not_taken_by_the_front_end").unwrap();
            let released = |list| -> Vec<_> {
                rows(outside, list).iter().map(|row| row.get("released").unwrap().clone()).collect()
            };
            assert_eq!(released("read_changed"), [Value::Bool(false)], "{outside:?}");
            assert_eq!(released("not_asked"), [Value::Bool(true)], "{outside:?}");

            fs::remove_dir_all(root.join("store")).unwrap();
            let both = |_: &Path| vec![allowed.clone(), format!("--publish-unconfirmed={id}")];
            let left = program.run(&root, (mode, standard), both, |_| {});
            assert_eq!(left.code, 5, "{}", left.said);
            let lines = [
                format!("NOT CONFIRMED: 1 commands, {main}"),
                format!(
                    "NOT CONFIRMED: 1 commands, {path}, which does not say what files they read"
                ),
            ];
            assert!(left.patch.starts_with(&format!("{}\n", lines.join("\n"))), "{}", left.patch);
            assert_eq!(rows(left.summary(), "not_confirmed"), lines.map(Value::Str));
        }
    }
}

/// §7 and §8: where only the compiler can say whether a command reads a changed
/// file, and it is not on the machine, the image is published with the mark
/// that the option asks for: for a reader of which the front end lists no such
/// file, and for a command that the front end does not take.
#[test]
fn wp713_a_command_that_nobody_can_ask_is_marked_not_compiled() {
    let mut compilers = gccs("a command whose compiler is not there");
    compilers.push(clang());
    let other = [("n.cpp", "int other() { return 1; }\n")];
    let commands: [(&str, &[&str], &str, &[_]); 2] = [
        ("reader", &["-O2"], "n.cpp", &other),
        // The database has an entry of the front end's for `m.cpp` too.
        ("outside", &["-O2", "-DOTHER", "-fprofile-generate"], "m.cpp", &[]),
    ];
    for compiler in &compilers {
        let path = compiler.path.to_str().unwrap();
        for (tag, words, file, extra) in commands {
            let program = Program {
                main: RIGHT,
                extra,
                commands: &[(path, &["-O2"], "m.cpp"), (ABSENT, words, file)],
            };
            for (standard, mode) in STANDARDS.into_iter().zip(LADDERS) {
                let root = place(&format!("absent-{tag}"), compiler, standard, mode);
                let allow = |_: &Path| vec![format!("--allow-not-compiled={ABSENT}")];
                let left = program.run(&root, (mode, standard), allow, |_| {});
                assert_eq!(left.code, 4, "{tag}: {}", left.said);
                let line = format!("NOT COMPILED: 1 commands, {ABSENT}");
                assert!(left.patch.starts_with(&format!("{line}\n")), "{tag}: {}", left.patch);
                assert!(left.patch.contains("namespace acme"), "{tag}: {}", left.patch);
                assert_eq!(rows(left.summary(), "not_compiled"), [Value::Str(line)], "{tag}");
                returns(&root, compiler, standard, None, [7, 7]);
            }
        }
    }
}

/// §9: what `--only` leaves out is not compared. The run says how many
/// readers that are, and which, and publishes nothing.
#[test]
fn wp713_the_readers_that_only_leaves_out_are_named() {
    let path = clang().path;
    let path = path.to_str().unwrap();
    let other = [("../other.cpp", "int other() { return 0; }\n"), ("../third.S", "\n")];
    let program = Program {
        main: RIGHT,
        extra: &other,
        commands: &[
            (path, &["-O2"], "m.cpp"),
            (path, &["-O2"], "../other.cpp"),
            (path, &["-O2"], "../third.S"),
        ],
    };
    let runs = [("some", Some("--only=m.cpp"), 2), ("all", None, 0)];
    for ((tag, only, count), mode) in runs.into_iter().flat_map(|r| LADDERS.map(|m| (r, m))) {
        let root = place(&format!("only-{tag}"), &clang(), "c++20", mode);
        let only = |_: &Path| only.map(str::to_owned).into_iter().collect();
        let left = program.run(&root, (mode, "c++20"), only, |_| {});
        assert_eq!(left.code, 0, "{}", left.said);
        assert_eq!(left.patch.contains("namespace acme"), count == 0, "{}", left.said);
        let line = "not compared: 2 reader(s) that --only or --limit leaves out\n";
        assert_eq!(left.said.contains(line), count == 2, "{}", left.said);
        let listed = match left.summary().get("not_selected") {
            Some(Value::Array(listed)) => listed.clone(),
            _ => Vec::new(),
        };
        let names = ["other.cpp", "third.S"].iter().take(count);
        let names = names.map(|n| Value::Str(root.join(n).display().to_string()));
        assert_eq!(listed, names.collect::<Vec<_>>(), "{}", left.said);
    }
}

/// Only Clang reads the range-based `for` of `sum` otherwise in the image.
const RANGE_FOR: [&str; 2] = [
    "#pragma once
namespace other {
struct It { const int *p; };
struct Any { It i; Any(It x) : i(x) {} };
inline bool operator!=(It a, Any b) { return a.p + 1 != b.i.p; }
inline It &operator++(It &a) { ++a.p; return a; }
inline int operator*(It a) { return *a.p; }
struct R {
  int d[3] = {1, 2, 4};
  It begin() const { return {d}; }
  It end() const { return {d + 3}; }
};
}
namespace legacy { inline bool operator!=(other::It a, other::It b) { return a.p != b.p; } }
",
    "#include \"dep/dep.h\"
namespace legacy {
inline constexpr auto sum = [](const auto &q) { int s = 0; for (int v : q) s += v; return s; };
int run() { return sum(other::R()); }
}
int main() { return legacy::run(); }
",
];

/// §7: g++ emits the same for an image that Clang builds to 3 and not to 7. It
/// does not stand in for Clang, which is there or is only a name, unless the
/// command line takes it, and then the run, the summary and the patch say so.
#[test]
fn wp713_another_compiler_stands_in_only_with_a_mark() {
    let own = clang();
    let own_path = own.path.to_str().unwrap();
    let extra = [("dep/dep.h", RANGE_FOR[0])];
    for gcc in &gccs("a compiler that stands in for Clang") {
        for standard in STANDARDS {
            for (tag, written) in [("there", own_path), ("absent", "/nowhere/bin/clang++-19")] {
                let program = Program {
                    main: RANGE_FOR[1],
                    extra: &extra,
                    commands: &[(written, &[], "m.cpp")],
                };
                let named = format!("--compiler={written}={}", gcc.path.display());
                let allowed = format!("--allow-not-compiled={written}");
                let mode = LADDERS[0];

                let root = place(&format!("instead-{tag}"), gcc, standard, "");
                let options = |_: &Path| vec![named.clone()];
                let left = program.run(&root, (mode, standard), options, |_| {});
                assert_eq!((left.code, left.patch.as_str()), (3, ""), "{}", left.said);
                assert!(left.summary.is_none(), "{}", left.said);
                assert!(left.said.contains(&format!("`{allowed}` takes it")), "{}", left.said);

                let root = place(&format!("instead-{tag}-allowed"), gcc, standard, "");
                let options = |_: &Path| vec![named.clone(), allowed.clone()];
                let left = program.run(&root, (mode, standard), options, |_| {});
                assert_eq!(left.code, 4, "{}", left.said);
                let line = format!(
                    "COMPILED BY ANOTHER: 1 commands, {written} by {} (",
                    gcc.path.display()
                );
                assert!(
                    left.patch.starts_with(&line) && left.said.contains(&line),
                    "{}",
                    left.said
                );
                assert_eq!(rows(left.summary(), "compiled_by_another").len(), 1, "{}", left.said);
                // KNOWN WRONG by that option.
                returns(&root, &own, standard, None, [7, 3]);
                returns(&root, gcc, standard, None, [7, 7]);
            }
        }
    }
    // The same compiler at another place has no mark.
    let written = "/nowhere/bin/clang++-19";
    let program = Program { main: RIGHT, extra: &[], commands: &[(written, &["-O2"], "m.cpp")] };
    let root = place("instead-same", &own, "c++20", "");
    let options = |_: &Path| vec![format!("--compiler={written}={own_path}")];
    let left = program.run(&root, (LADDERS[0], "c++20"), options, |_| {});
    assert_eq!(left.code, 0, "{}", left.said);
    assert!(left.patch.starts_with("---"), "{}", left.patch);
}

/// A program in `dir` that runs `line`.
fn script(dir: &Path, name: &str, line: &str) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let program = dir.join(name);
    fs::write(&program, format!("#!/bin/sh\n{line}\n")).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    program
}

/// The directory from which the compiler reads `<cstddef>`.
fn library_of(compiler: &Compiler) -> PathBuf {
    let args = ["-M", "-include", "cstddef", "-x", "c++", "/dev/null"];
    let output = (compiler.build)().args(args).output().unwrap();
    let text = String::from_utf8(output.stdout).unwrap();
    let file = text.split_whitespace().find(|word| word.ends_with("/cstddef"));
    fs::canonicalize(Path::new(file.expect("a C++ library")).parent().unwrap()).unwrap()
}

/// §7: a compiler that reads another C++ library than the front end is
/// refused for a right image, and so is a script, for which the front end has
/// no library at all. The same compiler behind a script that is named for it
/// has an answer.
#[test]
fn wp713_a_compiler_with_another_library_is_refused() {
    let main = format!("#include <cstddef>\n{RIGHT}");
    let mut compilers = gccs("another library");
    compilers.push(clang());
    for (standard, mode) in STANDARDS.into_iter().zip(LADDERS) {
        for compiler in &compilers {
            let path = compiler.path.to_str().unwrap();
            // The front end reads the library that Clang takes, the newest.
            let differs = library_of(compiler) != library_of(&clang());
            for (tag, why) in [
                ("other", Some("library mismatch: ")),
                ("same", differs.then_some("library mismatch: ")),
                ("wrapper", Some("is not known to be a compiler")),
            ] {
                let root = place(&format!("library-{tag}"), compiler, standard, mode);
                let library = root.join("include/c++/1");
                fs::create_dir_all(&library).unwrap();
                fs::write(library.join("cstddef"), "#pragma once\n").unwrap();
                let more = if tag == "other" {
                    format!("-nostdinc++ -isystem {} ", library.display())
                } else {
                    String::new()
                };
                let own = script(&root, tag, &format!("exec {path} {more}\"$@\""));
                let own = own.to_str().unwrap();
                let (written, options) = if tag == "wrapper" {
                    (own, Vec::new())
                } else {
                    (path, vec![format!("--compiler={path}={own}")])
                };
                let program =
                    Program { main: &main, extra: &[], commands: &[(written, &["-O2"], "m.cpp")] };
                let left = program.run(&root, (mode, standard), |_| options.clone(), |_| {});
                let Some(why) = why else {
                    assert_eq!(left.code, 0, "{tag}: {}", left.said);
                    returns(&root, compiler, standard, None, [7, 7]);
                    continue;
                };
                assert_eq!(left.patch, "", "{tag}: {}", left.said);
                let [reader] = rows(left.summary(), "unconfirmed") else { panic!("{}", left.said) };
                let said = get_str(reader, "reason").unwrap();
                assert!(said.contains(why), "{tag}: {said}");
            }
        }
    }
}

/// §5: a dependency file that `-Wp,` asks for is not written, and does not take
/// the place of our own. A definition stays: without it the file does not
/// compile.
#[test]
fn wp713_a_dependency_file_of_the_preprocessor_is_left_out() {
    let main = "namespace legacy { struct E { int v; }; }
int main() { return legacy::E{X}.v; }
";
    for compiler in &gccs("a dependency file of the preprocessor") {
        let path = compiler.path.to_str().unwrap();
        for option in ["-Wp,-MD,user.d", "-Wp,-MMD,user.d"] {
            for standard in STANDARDS {
                for mode in LADDERS {
                    let tag = format!("depends{}", if option.contains("MMD") { "-mm" } else { "" });
                    let root = place(&tag, compiler, standard, mode);
                    let program = Program {
                        main,
                        extra: &[],
                        commands: &[(path, &[option, "-Wp,-DX=7"], "m.cpp")],
                    };
                    let own = |src: &Path| {
                        // No unit reads that owned file.
                        vec![format!("--unobserved={}", src.join("user.d").display())]
                    };
                    let left = program.run(&root, (mode, standard), own, |src| {
                        fs::write(src.join("user.d"), "of the build\n").unwrap();
                    });
                    assert_eq!(left.code, 0, "{}", left.said);
                    assert!(left.patch.contains("namespace acme"), "{}", left.said);
                    let own = fs::read_to_string(root.join("src/user.d")).unwrap();
                    assert_eq!(own, "of the build\n");
                    returns(&root, compiler, standard, Some("-DX=7"), [7, 7]);
                }
            }
        }
    }
}

/// §5: both compiles take the precompiled header of the source and never read
/// the changed file, whose image returns 50 and not 7. The twin has no
/// precompiled header there, and the comparison sees the call.
#[test]
fn wp713_a_precompiled_header_of_a_changed_file_is_refused() {
    let all = "#pragma once
namespace legacy {
namespace v1 { struct S { int v; }; }
using namespace v1;
}
namespace acme { namespace { typedef int S; } }
inline int which(legacy::v1::S *) { return 7; }
inline int which(void *) { return 50; }
inline int run() { struct legacy::S *p = nullptr; return which(p); }
";
    let same = "#pragma once
namespace legacy { inline int one() { return 7; } }
inline int run() { return legacy::one(); }
";
    let main = "#include <all.h>\nint main() { return run(); }\n";
    for compiler in &gccs("a precompiled header") {
        let path = compiler.path.to_str().unwrap();
        for standard in STANDARDS {
            for (tag, text, precompiled) in
                [("wrong", all, true), ("right", same, true), ("plain", same, false)]
            {
                let root = place(&format!("precompiled-{tag}"), compiler, standard, "");
                let pch = root.join("pch");
                let flags = ["-O2", &format!("-I{}", pch.display()), "-I."];
                let program = Program {
                    main,
                    extra: &[("all.h", text)],
                    commands: &[(path, &flags, "m.cpp")],
                };
                let left = program.run(&root, (LADDERS[1], standard), nothing, |src| {
                    fs::create_dir_all(&pch).unwrap();
                    if !precompiled {
                        return;
                    }
                    let mut run = (compiler.build)();
                    run.args([&format!("-std={standard}"), "-O2", "-x", "c++-header"]);
                    run.arg(src.join("all.h")).arg("-o").arg(pch.join("all.h.gch"));
                    let out = run.output().unwrap();
                    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
                });
                if !precompiled {
                    assert_eq!(left.code, 0, "{}", left.said);
                    assert!(left.patch.contains("namespace acme"), "{}", left.said);
                    continue;
                }
                assert_eq!(left.patch, "", "{}", left.said);
                let summary = format!("{:?}", left.summary());
                let header = root.join("src/all.h");
                let why = format!(
                    "the compile of the image did not read {}: the compiler takes the \
                     precompiled header {} instead",
                    header.display(),
                    pch.join("all.h.gch").display()
                );
                assert!(summary.contains(&why), "{summary}");
            }
        }
    }
}
