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
        let side = builder.side(command, compiler, image, Names::Whole).unwrap();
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
        builder.side(&command(&dir, &["c++", "a.cpp"]), &compiler, image, Names::Whole).unwrap_err()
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
    // A compiler that writes something else than rules gave no list.
    let files = |text: &str| rules(text.as_bytes());
    assert_eq!(files("a.o: a.cpp\n\nb.o: b.cpp\n"), Some(vec!["a.cpp".into(), "b.cpp".into()]));
    assert_eq!(files("a.o: a.cpp\nand b.cpp\n"), None);
}

/// WP-713 §6: the key of a kept text has what the entry does not list.
#[test]
fn wp713_a_key_has_what_decides_a_text_beside_its_files() {
    let dir = scratch("key");
    let compiler = Compiler::ask(script(&dir, "c++", "echo 'c 1.0'")).unwrap();
    let of = |dir: &str, compiler: &Compiler| {
        let command = command(Path::new(dir), &["c++", "a.cpp"]);
        key(&command, &Line::of(&command), compiler, None)
    };
    let own = of("/one", &compiler);
    assert_eq!(of("/one", &compiler), own);
    assert_ne!(of("/two", &compiler), own);
    // The same bytes at another place start other programs.
    let elsewhere = Compiler { program: dir.join("bin/c++"), ..compiler.clone() };
    assert_ne!(of("/one", &elsewhere), own);
    let newer = Compiler { version: "c 1.1".into(), ..compiler.clone() };
    assert_ne!(of("/one", &newer), own);
}

/// WP-713 §8: a Fortran file with lines for a preprocessor that its compile
/// does not run has no list, for the list would follow them. The script says
/// what gfortran does.
#[test]
fn wp713_a_list_that_would_follow_lines_the_compile_does_not_is_none() {
    let dir = scratch("directives");
    let main = write(&dir, "a.f90", "end\n");
    let asked = |warning: &str| {
        let text = format!(
            r#"case " $* " in
*" --version "*) echo "GNU Fortran 14.2.0"; echo "Free Software Foundation, Inc."
  echo "see the source for copying conditions"; exit;;
*" -cpp "*) echo "a.o: {}"; exit;;
*" -M "*) echo "to generate dependencies use '-cpp'" >&2; exit 1;;
*" -fsyntax-only "*) echo "{warning}" >&2; exit;;
esac
exit 1"#,
            main.display()
        );
        let compiler = Compiler::ask(script(&dir, "gfortran", &text)).unwrap();
        assert_eq!(compiler.family, Some(Family::Gcc));
        let builder = Builder::new(dir.to_path_buf(), Limits::default());
        builder.asked(&command(&dir, &["gfortran", "-c", "a.f90"]), &compiler)
    };
    assert_eq!(asked(""), (3, Ok(BTreeSet::from([main.clone()]))));
    let (runs, said) = asked("Warning: a.f90:2: Illegal preprocessor directive");
    let why = "its list would follow the lines with `#`, which the compile does not";
    assert_eq!((runs, said.unwrap_err().as_str()), (2, why));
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
    let text = builder.side(&command, &compiler, None, Names::Whole).unwrap().text;
    let names: Vec<&str> = text.lines().filter_map(|l| l.split('=').next()).collect();
    assert_eq!(names, ["CCACHE_DISABLE", "LC_ALL", "OWN", "PATH", "SOURCE_DATE_EPOCH"]);
    assert!(text.contains("SOURCE_DATE_EPOCH=0\n") && text.contains("OWN=x\n"), "{text}");
    assert!(std::env::vars_os().count() > names.len());
}
