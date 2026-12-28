use std::fs;
use std::path::{Path, PathBuf};

use super::super::tests::{command, scratch, write};
use super::*;

fn words(line: &Line) -> Vec<&str> {
    line.argv.iter().map(|w| std::str::from_utf8(w).unwrap()).collect()
}

/// WP-713 §5: options that say what to write, and where, are taken out;
/// their look-alikes and what follows `--` stay.
#[test]
fn wp713_a_command_writes_its_text_and_nothing_else() {
    let of = |argv: &[&str]| {
        let line = Line::of(&command(Path::new("/"), argv));
        words(&line).into_iter().map(str::to_owned).collect::<Vec<_>>()
    };
    let end = ["-frandom-seed=slip", "-w", "-fno-lto", "-fno-verbose-asm", "-S"];
    let cases: [(&[&str], &[&str]); 14] = [
        (&["-c", "-o", "a.o", "-O2", "a.cpp"], &["-O2", "a.cpp"]),
        (&["-MMD", "-MF", "a.d", "-MT", "a.o", "-MP", "a.cpp"], &["a.cpp"]),
        (&["-g3", "-ggdb", "-Wall", "-Werror", "-oa.o", "a.cpp"], &["a.cpp"]),
        (&["-gcc-toolchain", "/g", "a.cpp"], &["-gcc-toolchain", "/g", "a.cpp"]),
        // The value of an option is no option.
        (&["-I", "-c", "-Wp,-DX=1", "a.cpp"], &["-I", "-c", "-Wp,-DX=1", "a.cpp"]),
        (&["-include", "-o", "a.cpp"], &["-include", "-o", "a.cpp"]),
        (&["-save-temps", "-flto", "a.cpp"], &["-flto", "a.cpp"]),
        (&["--output=a.o", "--output", "a.o", "a.cpp"], &["a.cpp"]),
        // The same said to the preprocessor. What else is said to it stays.
        (&["-Wp,-MD,a.d", "a.cpp"], &["a.cpp"]),
        (&["-Wp,-MMD,a.d", "-Wp,-MT,a.o,-MP", "a.cpp"], &["a.cpp"]),
        (&["-Wp,-DX=1,-MD,a.d,-UY", "a.cpp"], &["-Wp,-DX=1,-UY", "a.cpp"]),
        (&["-Wp,-include,-MDx", "a.cpp"], &["-Wp,-include,-MDx", "a.cpp"]),
        (
            &["-Xpreprocessor", "-MD", "-Xpreprocessor", "a.d", "-Xpreprocessor", "-DX", "a.cpp"],
            &["-Xpreprocessor", "-DX", "a.cpp"],
        ),
        (
            &["-Xclang", "-dependency-file", "-O1", "-Xclang", "a.d", "-Xclang", "-x", "a.cpp"],
            &["-O1", "-Xclang", "-x", "a.cpp"],
        ),
    ];
    for (argv, kept) in cases {
        let argv = [&["c++"], argv].concat();
        assert_eq!(of(&argv), [&["c++"], kept, &end].concat(), "{argv:?}");
    }
    assert_eq!(
        of(&["c++", "-c", "--", "-c"]),
        [&["c++"], &end[..], &["--", "-c"]].concat(),
        "what is added goes before `--`"
    );
    let seeded = of(&["c++", "-frandom-seed=7", "a.cpp"]);
    assert!(!seeded.contains(&end[0].to_owned()), "{seeded:?}");
}

/// WP-713 §5: the changed files are written, the rest is a link, and a link
/// of the source to a changed file leads to the changed one.
#[test]
fn wp713_a_tree_is_the_source_with_the_changed_files() {
    let dir = scratch("tree");
    let source = dir.join("src");
    let changed = write(&source, "lib/a.h", "old\n");
    write(&source, "lib/b.h", "beside\n");
    write(&source, "other/c.h", "far\n");
    symlink("lib/a.h", source.join("also.h")).unwrap();
    let image = [(changed.clone(), b"new\n".to_vec())].into();
    let tree = Tree::build(dir.join("image"), &image, [source.clone()]).unwrap();
    let root = dir.join("image");
    let at = |path: &str| root.join(below(&source.join(path)));
    let read = |path: &str| fs::read_to_string(at(path)).unwrap();
    assert_eq!([read("lib/a.h"), read("also.h")], ["new\n", "new\n"]);
    assert_eq!([read("lib/b.h"), read("other/c.h")], ["beside\n", "far\n"]);
    assert!(at("lib/b.h").is_symlink() && at("other").is_symlink() && !at("lib").is_symlink());
    let time = |path: &Path| fs::metadata(path).unwrap().modified().unwrap();
    assert_eq!(time(&at("lib/a.h")), time(&changed));
    assert_eq!(tree.source_path(&at("lib/a.h")), Some(changed.clone()));
    assert_eq!(tree.source_path(&changed), None);
    assert_eq!(fs::read_to_string(&changed).unwrap(), "old\n");
    drop(tree);
    assert!(!root.exists() && changed.exists());
}

/// WP-713 §5: a command on the tree reads its own files, by absolute and
/// relative paths, and the paths a program sees stay those of the source.
#[test]
fn wp713_a_command_line_leads_into_the_tree() {
    let dir = scratch("line");
    let source = dir.join("src");
    let main = write(&source, "a.cpp", "old\n");
    write(&source, "inc/b.h", "\n");
    fs::create_dir_all(dir.join("build")).unwrap();
    let build = dir.join("build");
    let image = [(main.clone(), b"new\n".to_vec())].into();
    let tree = Tree::build(dir.join("image"), &image, [build.clone()]).unwrap();
    let there = |path: &Path| dir.join("image").join(below(path));
    let include = format!("-I{}", source.join("inc").display());
    let own = format!("-I{}", source.display());
    let shown = main.display().to_string();
    for (directory, file) in [(&build, "../src/a.cpp"), (&build, &shown), (&source, "a.cpp")] {
        let argv = ["c++", &own, &include, "-I/usr/include", file];
        let line = tree.line(&Line::of(&command(directory, &argv)));
        assert_eq!(line.directory, there(directory));
        let argv = words(&line);
        let own = format!("-I{}", there(&source).display());
        assert_eq!(argv[1..4], [&own, &include, "-I/usr/include"], "{file}");
        let read = fs::read_to_string(line.directory.join(argv[4])).unwrap();
        assert_eq!(read, "new\n", "{file}");
        // The longest prefix is last: gcc takes the last that fits.
        let maps: Vec<_> =
            argv.iter().filter_map(|w| w.strip_prefix("-ffile-prefix-map=")).collect();
        assert!(maps.is_sorted_by_key(|m| m.split_once('=').unwrap().0.len()), "{maps:?}");
        let root = format!("{}/=/", dir.join("image").display());
        assert_eq!(maps[0], root, "{maps:?}");
    }
    // A directory the tree does not have is that of the source.
    let elsewhere = PathBuf::from("/usr");
    let line = tree.line(&Line::of(&command(&elsewhere, &["c++", &shown])));
    assert_eq!(line.directory, elsewhere);
    assert_eq!(words(&line)[1], there(&main).to_str().unwrap());
}

/// WP-862 §2: the words by which GCC and clang write no object, each as both
/// were seen to do. In doubt a command writes one.
#[test]
fn wp862_the_words_of_a_command_that_writes_no_object() {
    let cases: [(&[&str], bool); 35] = [
        (&["-c", "a.cpp"], false),
        (&["-x", "c++-header", "-c", "a.cpp"], true),
        (&["-xc++-header", "-c", "a.cpp"], true),
        (&["--language=c-header", "-c", "a.c"], true),
        (&["--language", "c++-header", "-c", "a.cpp"], true),
        (&["-c", "-o", "x.o", "a.h"], true),
        (&["-c", "a.tcc", "-O2", "-I", "d"], true),
        (&["-x", "none", "-c", "a.hpp"], true),
        // The language that is said last before the input is its own.
        (&["-x", "c++", "-c", "a.h"], false),
        (&["-x", "c++-header", "-x", "c++", "-c", "a.h"], false),
        (&["-x", "c++-header", "-x", "none", "-c", "a.cpp"], false),
        (&["-c", "a.cpp", "-x", "c++-header"], false),
        (&["-x", "c++-header", "a.h", "-x", "c++", "b.cpp"], false),
        (&["-c", "a.h", "b.cpp"], false),
        (&["-x", "c++-header", "-c", "--", "a.cpp"], true),
        (&["-c", "--", "-fsyntax-only"], false),
        // What stops the compiler, also beside `-c`.
        (&["-c", "-fsyntax-only", "a.cpp"], true),
        (&["-fsyntax-only", "-c", "-o", "x.o", "a.cpp"], true),
        (&["-fsyntax-only", "-fno-syntax-only", "-c", "a.cpp"], false),
        (&["--precompile", "-c", "a.cppm"], true),
        (&["-Xclang", "-emit-pch", "-c", "a.cpp"], true),
        // GCC reads it as `-e mit-pch`, and not every one of its compilers knows
        // the other.
        (&["-emit-pch", "-c", "a.cpp"], false),
        (&["-fmodule-only", "-c", "a.c"], false),
        // GCC gives an assembler file to the assembler all the same.
        (&["-fsyntax-only", "-c", "a.S"], false),
        (&["-fsyntax-only", "-c", "a.s"], false),
        (&["-fsyntax-only", "-x", "assembler-with-cpp", "-c", "a.cpp"], false),
        (&["-Xclang", "-emit-pch", "-c", "a.s"], false),
        // The value of an option is no option and no input.
        (&["-o", "a.h", "-c", "a.cpp"], false),
        (&["-MF", "a.h", "-c", "a.cpp"], false),
        (&["--output", "b.cpp", "-c", "a.h"], true),
        (&["-include", "a.h", "-c", "a.cpp"], false),
        (&["-D", "-fsyntax-only", "-c", "a.cpp"], false),
        (&["-include", "-fsyntax-only", "-c", "a.cpp"], false),
        // Any words can be in a file.
        (&["-c", "a.h", "@more"], false),
        (&["-c", "-fsyntax-only"], false),
    ];
    for (words, none) in cases {
        let argv = [&["c++"], words].concat();
        assert_eq!(writes_no_object(&command(Path::new("/"), &argv)), none, "{argv:?}");
    }
}

/// WP-862 §2: only an assembler file that is not preprocessed is its own text.
#[test]
fn wp862_the_words_of_an_assembler_file_that_is_read_as_written() {
    let cases: [(&[&str], Option<&str>); 11] = [
        (&["-c", "a.s"], Some("/d/a.s")),
        (&["-c", "/e/a.s", "-o", "a.o", "-I", "i", "-Wa,-W"], Some("/e/a.s")),
        (&["-x", "assembler", "-c", "a.txt"], Some("/d/a.txt")),
        (&["-x", "assembler", "-c", "a.S"], Some("/d/a.S")),
        (&["-c", "--", "-a.s"], Some("/d/-a.s")),
        (&["-x", "assembler-with-cpp", "-c", "a.s"], None),
        (&["-x", "assembler", "-x", "c++", "-c", "a.s"], None),
        (&["-c", "a.S"], None),
        (&["-c", "a.cpp"], None),
        (&["-c", "a.s", "b.s"], None),
        (&["-c", "a.s", "@more"], None),
    ];
    for (words, file) in cases {
        let argv = [&["cc"], words].concat();
        let read = read_as_written(&command(Path::new("/d"), &argv));
        assert_eq!(read.as_deref(), file.map(Path::new), "{argv:?}");
    }
}
