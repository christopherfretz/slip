use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use super::super::tests::{command, scratch, script, write};
use super::*;

/// A compiler that counts its runs in `runs`, writes the file it is given
/// and lists it. Its options come from the end: `-MF <d> -o <s>`.
const COUNTS: &str = r##"[ "$1" = --version ] && { echo "a compiler 1.2.3"; exit; }
echo run >> "$RUNS"
for word; do case "$word" in *.cpp) main=$word;; esac; last=$out; out=$word; done
while [ "$1" != -MF ]; do shift; done
{ echo "# $FLAVOUR"; cat "$main"; } > "$4"
echo "a.o: $main" > "$2""##;

/// WP-713 §6: a side is compiled once per run, and again as soon as the
/// source, the command, its environment, the compiler or the image is
/// another, or the entry is damaged.
#[test]
fn wp713_a_side_is_kept_while_nothing_it_depends_on_changes() {
    let dir = scratch("cache");
    let cache = dir.join("cache");
    fs::create_dir(&cache).unwrap();
    let main = write(&dir, "a.cpp", "one\n");
    let runs = write(&dir, "runs", "");
    let program = script(&dir, "c++", COUNTS);
    let mut compiler = Compiler::ask(program.clone()).unwrap();
    assert_eq!((compiler.version.as_str(), compiler.major()), ("a compiler 1.2.3", Some("1")));
    let builder = Builder::new(cache.clone(), Limits::default());
    let var = |name: &str, value: &str| slip_model::EnvVar {
        name: name.as_bytes().to_vec(),
        value: value.as_bytes().to_vec(),
    };
    let mut command = command(&dir, &["c++", "a.cpp"]);
    command.env = vec![var("RUNS", runs.to_str().unwrap()), var("FLAVOUR", "x")];
    let mut told = 0;
    let mut now = |command: &Command, compiler: &Compiler, image: Option<&OfImage<'_>>| {
        let side = builder.side(command, compiler, image, &[]).unwrap();
        let before =
            std::mem::replace(&mut told, fs::read_to_string(&runs).unwrap().lines().count());
        (told - before, side.text)
    };
    assert_eq!(now(&command, &compiler, None), (1, "# x\none\n".into()));
    assert_eq!(now(&command, &compiler, None), (0, "# x\none\n".into()));
    // Same size, so only the time or the contents tell.
    fs::write(&main, "two\n").unwrap();
    let later = fs::metadata(&main).unwrap().modified().unwrap() + Duration::from_secs(2);
    fs::File::options().write(true).open(&main).unwrap().set_modified(later).unwrap();
    assert_eq!(now(&command, &compiler, None), (1, "# x\ntwo\n".into()));
    command.env[1] = var("FLAVOUR", "y");
    assert_eq!(now(&command, &compiler, None), (1, "# y\ntwo\n".into()));
    command.argv.insert(1, b"-O2".to_vec());
    assert_eq!(now(&command, &compiler, None).0, 1);
    compiler.content = Digest([1; 32]);
    assert_eq!(now(&command, &compiler, None).0, 1);
    assert_eq!(now(&command, &compiler, None).0, 0);
    for entry in fs::read_dir(&cache).unwrap() {
        let path = entry.unwrap().path();
        let mut bytes = fs::read(&path).unwrap();
        bytes[9] ^= 1;
        fs::write(&path, bytes).unwrap();
    }
    assert_eq!(now(&command, &compiler, None), (1, "# y\ntwo\n".into()));

    // An image is another side, and so is another image.
    let inputs = BTreeSet::from([main.clone()]);
    for text in ["three\n", "four\n"] {
        let changed = [(main.clone(), text.as_bytes().to_vec())].into();
        let tree = Tree::build(dir.join("image"), &changed, []).unwrap();
        let changed = [(main.clone(), content_digest(text.as_bytes()))].into();
        let image = OfImage { tree: &tree, changed: &changed, inputs: &inputs };
        assert_eq!(now(&command, &compiler, Some(&image)), (1, format!("# y\n{text}")));
        assert_eq!(now(&command, &compiler, Some(&image)).0, 0);
    }
    assert_eq!(now(&command, &compiler, None).0, 0);
}

/// WP-713 §8: a compile that fails says why, and one that read a changed
/// file of the source for the image is no answer.
#[test]
fn wp713_a_failed_compile_has_a_reason() {
    let dir = scratch("failed");
    let main = write(&dir, "a.cpp", "one\n");
    let side = |text: &str, image: Option<&OfImage<'_>>| {
        let program = script(
            &dir,
            "c++",
            &format!("[ \"$1\" = --version ] && {{ echo c 1.0; exit; }}\n{text}"),
        );
        let compiler = Compiler::ask(program).unwrap();
        let builder = Builder::new(dir.to_path_buf(), Limits::default());
        builder.side(&command(&dir, &["c++", "a.cpp"]), &compiler, image, &[]).unwrap_err()
    };
    let said = side("echo 'note: x' >&2; echo 'a.cpp:1: error: no' >&2; exit 1", None);
    assert_eq!(said, "does not compile: a.cpp:1: error: no");
    assert_eq!(side("exit 1", None), "does not compile: no message");
    assert!(side("exit 0", None).starts_with("the compiler wrote no text"));
    let changed = [(main.clone(), b"two\n".to_vec())].into();
    let tree = Tree::build(dir.join("image"), &changed, []).unwrap();
    let changed = [(main.clone(), content_digest(b"two\n"))].into();
    let inputs = BTreeSet::from([main.clone()]);
    let image = OfImage { tree: &tree, changed: &changed, inputs: &inputs };
    let reads = format!(
        "while [ \"$1\" != -MF ]; do shift; done\necho > \"$4\"\necho \"a.o: {}\" > \"$2\"",
        main.display()
    );
    let said = side(&reads, Some(&image));
    assert_eq!(said, format!("the compiler read {} of the source for the image", main.display()));
}

/// WP-713 §7: only a program that answers `--version` is a compiler.
#[test]
fn wp713_a_program_without_a_version_is_no_compiler() {
    let dir = scratch("version");
    let ask = |text: &str| Compiler::ask(script(&dir, "c++", text));
    assert!(ask("exit 0").unwrap_err().ends_with("does not answer `--version`"));
    assert!(ask("echo c 1.0; exit 3").is_err());
    let major = |line: &str| ask(&format!("echo '{line}'")).unwrap().major().map(str::to_owned);
    assert_eq!(major("g++ (Debian 14.2.0-19) 14.2.0").as_deref(), Some("14"));
    assert_eq!(major("Debian clang version 19.1.7 (3+b1)").as_deref(), Some("19"));
    assert_eq!(major("a compiler"), None);
}

/// WP-713 §6: the rule for `make`, with the names it escapes.
#[test]
fn wp713_the_list_of_files_is_read_whole() {
    let of = |rule: &str| {
        let files = dependencies(rule.as_bytes());
        files.into_iter().map(|p| p.to_str().unwrap().to_owned()).collect::<Vec<_>>()
    };
    assert_eq!(of("a.o: a.cpp /x/b.h \\\n  c.h\n"), ["a.cpp", "/x/b.h", "c.h"]);
    assert_eq!(of("a.o: my\\ file.h a$$b.h \\\r\n c\\#.h\n"), ["my file.h", "a$b.h", "c#.h"]);
    assert_eq!(of("a.o:"), [""; 0]);
}

/// WP-713 §7: the C++ library a compile read.
#[test]
fn wp713_a_compile_reads_one_library() {
    let of = |paths: &[&str]| {
        library(&paths.iter().map(|p| (PathBuf::from(p), Digest([0; 32]))).collect())
    };
    assert_eq!(of(&["/usr/include/stdio.h", "/w/a.cpp"]), Ok(None));
    let own = ["/usr/include/c++/14/vector", "/usr/include/c++/14/bits/a.h", "/w/a.cpp"];
    assert_eq!(of(&own), Ok(Some(PathBuf::from("/usr/include/c++/14"))));
    let two = of(&["/usr/include/c++/13/vector", "/usr/include/c++/14/bits/a.h"]);
    assert_eq!(two.unwrap_err(), "/usr/include/c++/13 and /usr/include/c++/14");
}

/// A program is looked for where the command would find it.
#[test]
fn wp713_a_relative_program_belongs_to_its_directory() {
    let dir = scratch("program");
    let program = script(&dir, "tools/c++", "exit");
    assert_eq!(find_program("tools/c++".as_ref(), &dir), Some(program));
    assert_eq!(find_program("tools/c++".as_ref(), Path::new("/")), None);
    assert_eq!(find_program("no-such-program".as_ref(), &dir), None);
}

/// WP-713 §5: a compile has the environment of its command and none of ours,
/// and one time for both sides.
#[test]
fn wp713_a_compile_has_the_environment_of_its_command() {
    let dir = scratch("environment");
    write(&dir, "a.cpp", "one\n");
    // `env` lists what it was given; a shell would add to it.
    let writes = r#"[ "$1" = --version ] && { echo "a compiler 1.2.3"; exit; }
while [ "$1" != -MF ]; do shift; done
env | grep -v -e '^PWD=' -e '^SHLVL=' -e '^_=' -e '^OLDPWD=' | sort > "$4"
echo "a.o: a.cpp" > "$2""#;
    let compiler = Compiler::ask(script(&dir, "c++", writes)).unwrap();
    let builder = Builder::new(dir.to_path_buf(), Limits::default());
    let mut command = command(&dir, &["c++", "a.cpp"]);
    let own = slip_model::EnvVar { name: b"OWN".to_vec(), value: b"x".to_vec() };
    command.env = vec![own];
    let text = builder.side(&command, &compiler, None, &[]).unwrap().text;
    let names: Vec<&str> = text.lines().filter_map(|l| l.split('=').next()).collect();
    assert_eq!(names, ["CCACHE_DISABLE", "LC_ALL", "OWN", "PATH", "SOURCE_DATE_EPOCH"]);
    assert!(text.contains("SOURCE_DATE_EPOCH=0\n") && text.contains("OWN=x\n"), "{text}");
    assert!(std::env::vars_os().count() > names.len());
}

/// Every file below `dir` with its contents.
fn listing(dir: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut found = BTreeMap::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(listing(&path));
            found.insert(path, Vec::new());
        } else {
            let bytes = fs::read(&path).unwrap();
            found.insert(path, bytes);
        }
    }
    found
}

/// The compiler `name`, or `None` with a message that the test harness does not
/// capture: the gate does not have every one.
fn compiler(name: &str) -> Option<Compiler> {
    let found = find_program(name.as_ref(), Path::new("/"));
    if found.is_none() {
        let said = format!("\n*** SKIPPED: what a compiler reads, the half of {name}. ***\n");
        io::Write::write_all(&mut io::stderr(), said.as_bytes()).unwrap();
    }
    found.map(|program| Compiler::ask(program).unwrap())
}

/// Files of several languages and a [`Builder`] with a directory of its own.
struct Question {
    source: crate::case_scratch::Scratch,
    own: crate::case_scratch::Scratch,
}

impl Question {
    fn new(tag: &str) -> Self {
        let source = scratch(&format!("question-{tag}"));
        for (name, text) in [
            ("a.cpp", "#include \"a.h\"\nint f() { return A; }\n"),
            ("a.h", "#define A 1\n"),
            ("a.S", "#include \"a.h\"\n.incbin \"blob\"\n"),
            ("b.s", ".include \"b.inc\"\n"),
            ("b.inc", ".incbin \"blob\"\n"),
            ("blob", "x"),
            ("m.F90", "module m\ninclude 'c.inc'\nend module m\n"),
            ("p.f90", "module p\ninclude 'c.inc'\nend module p\n"),
            ("c.inc", "integer :: k\n"),
            ("u.f90", "program u\nuse m\nend program u\n"),
            ("branch.f90", "program b\n#ifdef X\ninclude 'c.inc'\n#endif\nend program b\n"),
        ] {
            write(&source, name, text);
        }
        Self { source, own: scratch(&format!("question-{tag}-own")) }
    }

    /// The names of the files of ours that it reads, or why there is none. The directory of the
    /// command is the same before and after, and nothing is left in ours.
    fn asked(&self, compiler: &Compiler, words: &[&str]) -> (u64, Result<Vec<String>, String>) {
        let before = listing(&self.source);
        let builder = Builder::new(self.own.to_path_buf(), Limits::default());
        let argv = [&["c++"], words].concat();
        let (runs, said) = builder.asked(&command(&self.source, &argv), compiler);
        assert_eq!(listing(&self.source), before, "{}: {words:?}", compiler.version);
        assert_eq!(listing(&self.own), BTreeMap::new(), "{}: {words:?}", compiler.version);
        // Without those of the system.
        let name = |path: PathBuf| {
            let name = path.starts_with(&*self.source).then(|| path.file_name());
            name.map(|name| name.unwrap().to_str().unwrap().to_owned())
        };
        (runs, said.map(|files| files.into_iter().filter_map(name).collect()))
    }
}

/// WP-713 §8: a compiler is asked which files it reads, and the question leaves
/// the directory of the command as it is, whatever the command writes there.
#[test]
fn wp713_the_question_leaves_the_directory_of_the_command_as_it_is() {
    let both: &[&[&str]] = &[
        &["-c", "-o", "a.o"],
        &["-S"],
        &["-c", "-MD", "-MF", "user.d", "-MT", "x"],
        &["-c", "-MMD"],
        &["-c", "-Wp,-MD,user.d"],
        &["-c", "-Wp,-DX=1,-MMD,user.d"],
        &["-c", "-save-temps"],
        &["-c", "--save-temps"],
        &["-c", "-save-temps=obj", "-o", "a.o"],
        &["-c", "--coverage"],
        &["-c", "-fprofile-generate"],
        &["-c", "-flto"],
        &["-c", "-g", "-gsplit-dwarf"],
    ];
    let gcc: &[&[&str]] = &[
        &["-c", "-fstack-usage"],
        &["-c", "-fcallgraph-info"],
        &["-c", "-fdump-tree-all"],
        &["-c", "-fdump-rtl-all"],
        &["-c", "-fdump-lang-all"],
        &["-c", "-da"],
        &["-c", "-fopt-info-all=notes.txt"],
        &["-c", "-aux-info", "notes.txt"],
        &["-c", "-ftest-coverage", "-dumpbase", "x"],
        &["-c", "-fmodules-ts"],
        &["-c", "-fsave-optimization-record"],
        &["-c", "-freport-bug"],
        &["-c", "-Xpreprocessor", "-MD", "-Xpreprocessor", "user.d"],
    ];
    let clang: &[&[&str]] = &[
        &["-c", "-ftime-trace"],
        &["-c", "-fsave-optimization-record"],
        &["-c", "-emit-llvm"],
        &["-c", "-fstack-usage"],
        &["-c", "-MJ", "notes.json"],
        &["-c", "-Xclang", "-dependency-dot", "-Xclang", "notes.dot"],
        &[
            "-c",
            "-Xclang",
            "-dependency-file",
            "-Xclang",
            "user.d",
            "-Xclang",
            "-MT",
            "-Xclang",
            "x",
        ],
        &["-c", "-serialize-diagnostics", "notes.dia"],
        &["-c", "--serialize-diagnostics", "notes.dia"],
    ];
    for (name, more) in [("g++-13", gcc), ("g++", gcc), ("clang++-19", clang)] {
        let Some(compiler) = compiler(name) else { continue };
        let question = Question::new(name);
        for standard in ["-std=c++20", "-std=c++23"] {
            for options in both.iter().chain(more) {
                let words = [&[standard], *options, &["a.cpp"]].concat();
                let (_, said) = question.asked(&compiler, &words);
                assert_eq!(said, Ok(vec!["a.cpp".into(), "a.h".into()]), "{name} {words:?}");
            }
        }
        // Each input has a rule of its own.
        let (_, said) = question.asked(&compiler, &["-c", "a.cpp", "a.S"]);
        if name != "clang++-19" {
            assert_eq!(said.unwrap(), ["a.S", "a.cpp", "a.h"], "{name}");
        }
    }
}

/// Whether the GCC `name` has a Fortran compiler. It gives the bare name of a
/// program that it does not have.
fn compiles_fortran(name: &str) -> bool {
    let asked = process::command(name).arg("-print-prog-name=f951").output();
    let said = asked.ok().filter(|asked| asked.status.success());
    let program = said.map(|said| String::from_utf8(said.stdout).unwrap());
    let there = program.is_some_and(|program| Path::new(program.trim()).is_absolute());
    if !there {
        let said = format!(
            "\n*** SKIPPED: what a compiler reads, 1 command: {name} has no Fortran compiler (f951). ***\n"
        );
        io::Write::write_all(&mut io::stderr(), said.as_bytes()).unwrap();
    }
    there
}

/// WP-713 §8: the files of a command in another language than C++, and where
/// the compiler does not say them. An empty list is no answer: clang gives one
/// for what it hands on to another program.
///
/// STATED LIMIT: what the assembler reads for a file that is preprocessed first
/// is in no list, here `blob`.
#[test]
fn wp713_a_compiler_lists_what_it_reads_in_its_language() {
    let empty = "it lists nothing that it reads";
    for name in ["g++-13", "g++", "clang++-19"] {
        let Some(compiler) = compiler(name) else { continue };
        let question = Question::new(&format!("language-{name}"));
        let (runs, said) = question.asked(&compiler, &["-c", "-o", "a.o", "a.S"]);
        assert_eq!((runs, said.unwrap()), (1, vec!["a.S".into(), "a.h".into()]), "{name}");
        let (runs, said) = question.asked(&compiler, &["-c", "b.s"]);
        if name == "clang++-19" {
            assert_eq!(said.unwrap_err(), empty);
            // clang gives Fortran to the `g++` of the machine.
            if compiles_fortran("g++") {
                let (_, said) = question.asked(&compiler, &["-c", "m.F90"]);
                assert_eq!(said.unwrap_err(), empty);
            }
        } else {
            let read = ["b.inc", "b.s", "blob"].map(str::to_owned).to_vec();
            assert_eq!((runs, said), (2, Ok(read)), "{name}");
        }
        let (_, said) = question.asked(&compiler, &["-c", "-fno-such-option", "a.cpp"]);
        let said = said.unwrap_err();
        assert!(said.contains("no-such-option"), "{name}: {said}");
        let (_, said) = question.asked(&compiler, &["-c", "missing.cpp"]);
        assert!(said.unwrap_err().contains("missing.cpp"), "{name}");
    }
}

/// The same for Fortran, whose files are listed only by a compile, which writes
/// its modules. The branch of a file that is not preprocessed is not one for
/// the compile, and a module that is not built yet has no list at all.
#[test]
fn wp713_a_fortran_compiler_lists_what_it_reads() {
    for name in ["gfortran-13", "gfortran-14"] {
        let Some(compiler) = compiler(name) else { continue };
        let question = Question::new(name);
        for (file, runs) in [("m.F90", 1), ("p.f90", 3)] {
            for options in [&["-c"][..], &["-c", "-O2", "-J", "."], &["-S", "-J."]] {
                let (n, said) = question.asked(&compiler, &[options, &[file]].concat());
                assert_eq!((n, said.unwrap()), (runs, vec!["c.inc".into(), file.into()]), "{name}");
            }
        }
        let (_, said) = question.asked(&compiler, &["-c", "branch.f90"]);
        assert!(said.unwrap_err().contains("lines with `#`"), "{name}");
        let (_, said) = question.asked(&compiler, &["-c", "-cpp", "branch.f90"]);
        assert_eq!(said.unwrap(), ["branch.f90"], "{name}");

        let (_, said) = question.asked(&compiler, &["-c", "u.f90"]);
        assert!(said.unwrap_err().contains("m.mod"), "{name}");
        for (dir, option) in [(".", "-I."), ("modules", "-Jmodules")] {
            fs::create_dir_all(question.source.join(dir)).unwrap();
            let mut build = process::command(&compiler.program);
            build.current_dir(&question.source).args(["-c", "-o", "m.o", "-J", dir, "m.F90"]);
            assert!(build.status().unwrap().success());
            let (_, said) = question.asked(&compiler, &["-c", option, "u.f90"]);
            assert_eq!(said.unwrap(), ["m.mod", "u.f90"], "{name}");
            fs::remove_file(question.source.join(dir).join("m.mod")).unwrap();
        }
    }
}

/// WP-713 §8: a program that is neither a GCC nor a clang is not started with
/// the options of one.
#[test]
fn wp713_a_program_of_no_known_family_is_not_asked() {
    let dir = scratch("unknown-family");
    let started = write(&dir, "started", "");
    let text = format!(
        "[ \"$1\" = --version ] && {{ echo 'a compiler 1.2.3'; exit; }}\necho x >> {}",
        started.display()
    );
    let compiler = Compiler::ask(script(&dir, "nasm", &text)).unwrap();
    let question = Question::new("unknown-family");
    let (runs, said) = question.asked(&compiler, &["-f", "elf64", "a.S"]);
    let said = said.unwrap_err();
    assert!(said.starts_with("not asked: ") && said.contains("a compiler 1.2.3"), "{said}");
    assert_eq!((runs, fs::read_to_string(started).unwrap()), (0, String::new()));
}
