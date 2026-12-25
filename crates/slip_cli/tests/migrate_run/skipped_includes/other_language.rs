//! Databases with commands of another language beside the C++ ones
//! (`spec/cdb.md` §6.3, `spec/migrate.md` §1.1, WP-710). A Fortran source
//! holds no C++ name: its command is no build that the run failed to read,
//! and its file is no owned file that the run missed. Each report counts them
//! once. No Fortran compiler is needed: nothing here runs one.
use super::*;

const F90: &str = "program x\nend program x\n";
const FORTRAN: &str = "gfortran -std=legacy -O2 -c";

/// A header that C and C++ share.
const SHARED_H: &str = "\
#ifndef SHARED_H
#define SHARED_H
#ifdef __cplusplus
extern \"C\" {
#endif
int shared_c(int);
#ifdef __cplusplus
}
namespace legacy { struct S { int v; }; inline int f(S s) { return s.v; } }
#endif
#endif
";
/// Its C half: a parameter whose name is a C++ keyword.
const SHARED_C: &str = "#include \"own/shared.h\"\nint shared_c(int class) { return class; }\n";
/// A unit that compiles in GNU mode after C++20 alone.
const GNU23: &str = "\
#include \"own/own.h\"
#include \"own/shared.h\"
#ifdef __STRICT_ANSI__
#error strict
#endif
#if __cplusplus <= 202002L
#error old
#endif
int main() { return legacy::size(1) + legacy::f(legacy::S{4}) + shared_c(3); }
";

/// A program whose read-only header skips an include of owned code, and the
/// Fortran `commands`, whose files exist.
fn skips(commands: &[&str]) -> Program<'static> {
    let dep_h =
        format!("#pragma once\n{NAMES_OWNED}namespace dep {{ inline int k() {{ return 5; }} }}\n");
    let main = "#include \"own/own.h\"\n#include \"dep/dep.h\"\n\
                int main() { return legacy::size(1) + dep::k(); }\n";
    fortran(library("").with("code/m.cpp", main).with("dep/dep.h", &dep_h), commands)
}

fn fortran(mut program: Program<'static>, commands: &[&str]) -> Program<'static> {
    program.library = None;
    program.files.retain(|(file, _)| *file != "dep/dep.cpp");
    program.unread = words(commands);
    for command in &program.unread {
        let file: &'static str = command.last().unwrap()[2..].to_owned().leak();
        if !program.files.iter().any(|(f, _)| *f == file) {
            program.files.push((file, F90.to_owned()));
        }
    }
    program
}

/// The row of the summary: count, first file, how many are preprocessed, and
/// the first of those. The text says the same, once.
fn counted(what: &str, did: &Did) -> Option<(u64, String, u64, Option<String>)> {
    let said = did.text.lines().filter(|l| l.contains("Fortran")).collect::<Vec<_>>();
    let Some(rows) = did.summary.get("other_languages") else {
        assert_eq!(said, [""; 0], "{what}");
        return None;
    };
    let [row] = rows.as_array().unwrap() else { panic!("{what}: {rows:?}") };
    assert_eq!(get_str(row, "language"), Some("Fortran"), "{what}");
    let (count, first) = (get_u64(row, "count").unwrap(), get_str(row, "first").unwrap());
    let preprocessed = get_u64(row, "preprocessed").unwrap();
    let mut lines = vec![format!("{count} Fortran command(s) not read, the first {first}")];
    let other = get_str(row, "first_preprocessed");
    assert_eq!(other.is_some(), preprocessed > 0, "{what}: {row:?}");
    lines.extend(other.map(|other| {
        format!(
            "{preprocessed} preprocessed Fortran command(s) among them; they can include C \
             headers; the first {other}"
        )
    }));
    assert_eq!(said, lines, "{what}: {}", did.text);
    Some((count, first.to_owned(), preprocessed, other.map(str::to_owned)))
}

/// Published, every reader accepted, in a closed world, with the value `is`.
fn closed(what: &str, did: &Did, is: i32) {
    did.is_published(what, (is, is));
    assert_eq!(get_str(&did.summary, "world"), Some("closed"), "{what}: {}", did.text);
    assert!(did.summary.get("world_left_out").is_none(), "{what}");
}

// One database: a C++ unit in GNU mode, a C unit that shares an owned header
// with it, and a Fortran source.
#[test]
fn a_database_of_cxx_c_and_fortran_is_a_closed_world() {
    let program = Program { more: &["code/c.c"], ..library("") }
        .with("code/m.cpp", GNU23)
        .with("code/c.c", SHARED_C)
        .with("code/own/shared.h", SHARED_H);
    let program = fortran(program, &[&format!("{FORTRAN} @/other/x.f90")]);
    for mode in MODES {
        let what = format!("three languages {mode:?}");
        let did = program.migrate("other-three", "gnu++23", mode);
        closed(&what, &did, 11);
        assert!(did.patch.contains("namespace acme { struct S"), "{what}: {}", did.patch);
        let (count, first, preprocessed, _) = counted(&what, &did).unwrap();
        assert!(first.ends_with("/other/x.f90"), "{what}: {first}");
        assert_eq!((count, preprocessed), (1, 0), "{what}");
    }
}

// Its command names it, so it is no owned file that the run missed. An owned
// Fortran file of no command is one, and so is one that a command compiles
// as something Slip does not know.
#[test]
fn an_owned_fortran_source_is_no_gap_in_the_closure() {
    let command = format!("{FORTRAN} @/code/x.f90");
    for options in [&[], OPEN] {
        skips(&[&command]).with("dep/dep.h", DEP_H).every("other-owned", options, |what, did| {
            did.is_published(what, (9, 9));
            assert_eq!(counted(what, did).unwrap().0, 1, "{what}");
        });
    }
    let other = "nvcc -x cuda -c @/code/x.f90";
    for (name, commands) in [
        ("other-gap", &[][..]),
        ("other-gap-twice", &[&command, other]),
        ("other-gap-cuda", &[other]),
    ] {
        let mut program = skips(commands).with("code/x.f90", F90);
        program.stops = true;
        let did = program.migrate(name, "c++20", &ENGINE);
        assert!(did.text.contains("closure_gap: 1 owned file(s)"), "{name}: {}", did.text);
        assert!(did.text.contains("/code/x.f90"), "{name}: {}", did.text);
    }
}

const DEP_H: &str = "#pragma once\nnamespace dep { inline int k() { return 5; } }\n";

// A preprocessed source can include a C header that the change edits.
#[test]
fn preprocessed_fortran_is_counted_in_the_closed_world() {
    let config = "#define CONFIG_K 5\n#ifdef __cplusplus\n\
                  #define CONFIG_CALL(x) legacy::size(x)\n#endif\n";
    let main = "#include \"own/own.h\"\n#include \"own/config.h\"\n\
                int main() { return CONFIG_CALL(1) + CONFIG_K; }\n";
    let source = format!("#include \"own/config.h\"\n{F90}");
    let program = |file: &'static str, command: &str| {
        fortran(library(""), &[command])
            .with("code/m.cpp", main)
            .with("code/own/config.h", config)
            .with(file, &source)
    };
    for (name, file, command) in [
        ("other-preprocessed", "code/x.F90", "gfortran -I@/code -c @/code/x.F90"),
        ("other-cpp", "code/x.f90", "gfortran -cpp -I@/code -c @/code/x.f90"),
    ] {
        program(file, command).full().every(name, &[], |what, did| {
            closed(what, did, 9);
            assert!(did.patch.contains("acme::size(x)"), "{what}: {}", did.patch);
            let (count, first, preprocessed, other) = counted(what, did).unwrap();
            assert_eq!((count, preprocessed, Some(first)), (1, 1, other), "{what}");
        });
        // With builds that the database does not show, it is an owned file
        // that no command of the run reads.
        let mut program = program(file, command);
        program.stops = true;
        let did = program.migrate(&format!("{name}-open"), "c++20", &[&ENGINE, OPEN].concat());
        assert!(did.text.contains("closure_gap: 1 owned file(s)"), "{name}: {}", did.text);
    }
}

// A Fortran command does not open the world, so the skipped include stops
// nothing. What Slip does not know does: it may be C++ by another name.
#[test]
fn a_fortran_command_leaves_the_world_closed() {
    let command = format!("{FORTRAN} @/other/x.f90");
    for commands in [&[][..], &[command.as_str()]] {
        skips(commands).full().every("other-closed", &[], |what, did| {
            closed(what, did, 9);
            did.only(what, ("dep/dep.h", 3), "\"own/own.h\"", "/code/own/own.h");
            assert_eq!(counted(what, did).map(|c| c.0), (!commands.is_empty()).then_some(1));
        });
    }
    for unknown in ["nvcc -c @/other/x.cu", "gfortran @/other/x.f90 -c @/other/y.cpp"] {
        skips(&[&command, unknown]).every("other-unknown", &[], |what, did| {
            assert!(did.after.is_none(), "{what} {unknown}: {}", did.patch);
            assert_eq!(get_str(&did.summary, "world"), Some("open"), "{what} {unknown}");
            let left_out = get_str(first_left_out(did), "file").unwrap();
            assert!(unknown.ends_with(&left_out[left_out.len() - 5..]), "{what}: {left_out}");
            assert_eq!(counted(what, did).unwrap().0, 1, "{what} {unknown}");
        });
    }
}

/// Commands of which Slip cannot say that they hold no C++, each with the
/// reason it gives.
const UNKNOWN: [(&str, &str); 5] = [
    ("nvcc -c @/other/x.cu", "unsupported_language: .cu"),
    ("clang++ -x cuda -c @/other/x.cpp", "unsupported_language: cuda"),
    ("clang++ -c @/other/x.tpp", "unsupported_language: .tpp"),
    ("clang++ -c @/other/x.foo", "unsupported_language: .foo"),
    ("clang++ -c @/other/x", "unsupported_language: input `@/other/x` has no extension"),
];

/// The first row of the summary's `world_left_out`.
fn first_left_out(did: &Did) -> &Value {
    did.summary.get("world_left_out").and_then(|rows| rows.as_array()?.first()).unwrap()
}

// Each of them opens the world, and the answer names the command.
#[test]
fn a_command_that_slip_does_not_know_opens_the_world_and_is_named() {
    for (i, (command, why)) in UNKNOWN.into_iter().enumerate() {
        let did = skips(&[command]).migrate(&format!("other-kind-{i}"), "c++20", &ENGINE);
        assert!(did.after.is_none(), "{command}: {}", did.patch);
        assert_eq!(get_str(&did.summary, "world"), Some("open"), "{command}: {}", did.text);
        assert_eq!(did.code, 1, "{command}: {}", did.text);
        assert_eq!(get_str(&did.summary, "stop_reason"), Some("left_out_commands"), "{command}");
        let left_out = first_left_out(&did);
        let file = get_str(left_out, "file").unwrap();
        let (root, name) = file.rsplit_once("/other/").unwrap();
        assert!(command.ends_with(&format!("@/other/{name}")), "{command}: {file}");
        let why = why.replace('@', root);
        assert_eq!(get_str(left_out, "why"), Some(&*why), "{command}");
        let line = format!("world: open; the command of {file} left out ({why})");
        assert!(did.text.lines().any(|l| l == line), "{command}: {}", did.text);
        did.rests_on_the_declaration(command, 0, 0);
    }
}

// Assembler that the front end refuses holds no C++ name.
#[test]
fn assembly_does_not_open_the_world() {
    for (i, command) in [
        "clang++ -c @/other/x.sx",
        "clang++ -x assembler-with-cpp -c @/other/x.cpp",
        "nasm -f elf64 @/other/x.asm",
    ]
    .into_iter()
    .enumerate()
    {
        skips(&[command]).every(&format!("other-assembly-{i}"), &[], |what, did| {
            closed(what, did, 9);
            assert_eq!(did.code, 0, "{what}: {}", did.text);
            let file = command.rsplit("@/").next().unwrap();
            let line = did.text.lines().find(|l| l.starts_with("1 assembler command(s) not read"));
            assert!(line.is_some_and(|l| l.ends_with(file)), "{what}: {}", did.text);
        });
    }
}

// An owned source that only such a command compiles is a file that the run
// missed: it stops, and names the file.
#[test]
fn an_owned_source_that_slip_does_not_know_is_a_gap_in_the_closure() {
    for (i, command) in
        ["nvcc -c @/code/x.cu", "clang++ -c @/code/x.tpp", "clang++ -c @/code/x.foo"]
            .into_iter()
            .enumerate()
    {
        for options in [&[], OPEN] {
            let mut program = skips(&[command]);
            program.stops = true;
            let name = format!("other-kind-owned-{i}-{}", options.len());
            let did = program.migrate(&name, "c++20", &[&ENGINE, options].concat());
            assert!(did.text.contains("closure_gap: 1 owned file(s)"), "{name}: {}", did.text);
            let file = command.rsplit('@').next().unwrap();
            assert!(did.text.contains(file), "{name}: {}", did.text);
        }
    }
    // A file without an extension may be a `LICENSE`: no gap, and the world
    // is open for the command.
    let did = skips(&["clang++ -c @/code/x"]).migrate("other-kind-bare", "c++20", &ENGINE);
    assert!(did.after.is_none() && !did.text.contains("closure_gap"), "{}", did.text);
    let left_out = get_str(first_left_out(&did), "file").unwrap();
    assert!(left_out.ends_with("/code/x"), "{left_out}");
}

// An assembler file by its name (`.s`, `.S`) is no compile, like an object
// file: it neither opens the world nor is a gap, owned or not. A `.S` can
// include a C header that the change edits: the run names the file, and what
// it reads of the owned code.
#[test]
fn an_assembler_file_by_its_name_leaves_the_world_closed_and_is_named() {
    let text = "#include \"own/config.h\"\n\t.long CONFIG_K\n";
    let reads = "touches_run file=@/code/own/config.h macro=CONFIG_K@@/code/own/config.h";
    let own = reads.replace(" macro", " file=@/code/x.S macro");
    for (i, (command, said)) in [
        ("clang -c @/other/x.s", "not_preprocessable (NotOneInput)"),
        ("clang -I@/code -c @/other/x.S", reads),
        ("clang -I@/code -x assembler-with-cpp -c @/other/x.S", reads),
        ("clang -I@/code -c @/code/x.S", &*own),
        // By its extension or its `-x`, of a command that is refused.
        ("clang -I@/code -c @/other/x.sx", reads),
        ("clang -I@/code -x assembler-with-cpp -c @/other/x.in", reads),
    ]
    .into_iter()
    .enumerate()
    {
        let file = command.rsplit("@/").next().unwrap();
        let program =
            skips(&[command]).with(file, text).with("code/own/config.h", "#define CONFIG_K 5\n");
        let did = program.migrate(&format!("other-assembler-{i}"), "c++20", &ENGINE);
        closed(command, &did, 9);
        did.rests_on_the_declaration(command, 0, 1);
        let lines: Vec<_> =
            did.text.lines().filter_map(|l| l.strip_prefix("  excluded ")).collect();
        let [line] = lines[..] else { panic!("{command}: {}", did.text) };
        let (path, answer) = line.split_once(": ").unwrap();
        let root = path.strip_suffix(file).unwrap().trim_end_matches('/');
        assert_eq!(answer, said.replace("@/", &format!("{root}/")), "{command}");
    }
}

#[test]
fn many_fortran_commands_are_one_line() {
    let commands: Vec<String> = (0..133)
        .map(|i| {
            let extension = if i % 10 == 7 { "F90" } else { "f90" };
            format!("{FORTRAN} @/other/x{i:03}.{extension}")
        })
        .collect();
    let commands: Vec<&str> = commands.iter().map(String::as_str).collect();
    let did = skips(&commands).migrate("other-many", "c++20", &ENGINE);
    closed("many", &did, 9);
    let (count, first, preprocessed, other) = counted("many", &did).unwrap();
    assert_eq!((count, preprocessed), (133, 13));
    assert!(first.ends_with("/other/x000.f90"), "{first}");
    assert!(other.unwrap().ends_with("/other/x007.F90"));
    // Each of the two files is named once.
    assert_eq!(did.text.matches("/other/x").count(), 2, "{}", did.text);
}

// A C source, or assembler, that the front end refuses is beside the closed
// world as Fortran is. Without the declaration it is an owned file that no
// command of the run reads.
#[test]
fn an_owned_c_or_assembler_source_that_is_refused_is_a_gap_in_the_open_world_alone() {
    for (i, command) in
        ["gcc -fno-lifetime-dse -c @/code/x.c", "clang++ -c @/code/x.sx"].into_iter().enumerate()
    {
        let did = skips(&[command]).migrate(&format!("other-owned-c-{i}"), "c++20", &ENGINE);
        closed(command, &did, 9);
        let mut program = skips(&[command]);
        program.stops = true;
        let options = [&ENGINE, OPEN].concat();
        let did = program.migrate(&format!("other-owned-c-open-{i}"), "c++20", &options);
        assert!(did.text.contains("closure_gap: 1 owned file(s)"), "{command}: {}", did.text);
    }
}
