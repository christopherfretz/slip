//! A C++ command of the database that nobody read is a build without an
//! answer, so the run publishes nothing (`spec/migrate.md` §1.1).
//! The program: a dependency's own source has a class `acme::Module` with an
//! inline member, and the moved class gets that name. Both members are then
//! one symbol, and the linker keeps one of them: 12 becomes 10. Only the
//! dependency's source can say so.
use super::*;

const MODULE_CPP: &str = "\
namespace legacy { struct Module { int k = 1; __attribute__((noinline)) int v() const { return k * 5; } }; }
int g();
int main() { return legacy::Module{}.v() + g(); }
";
const DEP_MODULE_CPP: &str = "\
namespace acme { struct Module { int k = 1; __attribute__((noinline)) int v() const { return k * 7; } }; }
int g() { return acme::Module{}.v(); }
";
/// An option of GCC that the front end does not know.
const UNKNOWN: &str = "-fno-lifetime-dse";
const DEP: &str = "dep/dep.cpp";
const ACCEPT: &str = "--accept-unread";
const SAID: &str = "not checked: names that only a command outside this database declares, or a \
                    library that no command of it reads";

/// The program, with the commands `unread` beside its own.
fn module(unread: &[&str]) -> Program<'static> {
    let mut program = library("");
    program.files.clear();
    program.library = Some(&[]);
    program.unread = words(unread);
    program.old_gcc = true;
    program.full().with("code/m.cpp", MODULE_CPP).with(DEP, DEP_MODULE_CPP)
}

fn dep_command(options: &str) -> String {
    format!("g++-13 {options} -c @/{DEP}")
}

/// The rows of `world_left_out`: file, why, accepted.
fn left_out(did: &Did) -> Vec<(String, String, bool)> {
    let rows = did.summary.get("world_left_out").and_then(Value::as_array).unwrap_or_default();
    let row = |row: &Value| {
        let accepted = row.get("accepted") == Some(&Value::Bool(true));
        let text = |key| get_str(row, key).unwrap().to_owned();
        (text("file"), text("why"), accepted)
    };
    rows.iter().map(row).collect()
}

fn holds(did: &Did) -> bool {
    did.summary.get("closed_world") == Some(&Value::Bool(true))
}

/// What every run says, whatever it answers.
fn says_what_no_run_checks(what: &str, did: &Did) {
    assert_eq!(did.text.matches(SAID).count(), 1, "{what}: {}", did.text);
    assert_eq!(get_str(&did.summary, "not_checked"), Some(SAID), "{what}");
}

/// Stopped for `files`, each with its reason.
fn stops_for(what: &str, did: &Did, files: &[(&str, &str)]) {
    did.publishes_nothing(what);
    assert_eq!(did.code, 1, "{what}: {}", did.text);
    assert_eq!(get_str(&did.summary, "stop_reason"), Some("left_out_commands"), "{what}");
    assert!(rounds_of(&did.summary).is_empty(), "{what}");
    assert!(!holds(did), "{what}");
    assert_eq!(get_str(&did.summary, "world"), Some("open"), "{what}");
    let rows = left_out(did);
    assert_eq!(rows.len(), files.len(), "{what}: {rows:?}");
    let head = format!("left_out_commands: {} C++ command(s) of the database", files.len());
    assert!(did.text.contains(&head), "{what}: {}", did.text);
    for ((file, why, accepted), (name, reason)) in rows.iter().zip(files) {
        assert!(file.ends_with(name) && why.contains(reason) && !accepted, "{what}: {rows:?}");
        // One line for the option, or one for the command.
        let line = match why.strip_prefix("unsupported_flag: ") {
            Some(option) => format!("\n  option {option}: "),
            None => format!("\n  {file} ({why})\n"),
        };
        assert!(did.text.contains(&line), "{what}: {}", did.text);
    }
    assert!(did.text.contains(&format!("`{ACCEPT} <file or @list>`")), "{what}: {}", did.text);
    assert!(did.text.contains("\nmoved 0/"), "{what}: {}", did.text);
    says_what_no_run_checks(what, did);
}

#[test]
fn a_dependency_that_is_read_keeps_the_class() {
    let mut program = module(&[]);
    program.listed = true;
    program.every("left-out-read", &[], |what, did| {
        assert_eq!(did.code, 0, "{what}: {}", did.text);
        assert!(did.before.iter().all(|v| *v == 12), "{what}: {:?}", did.before);
        assert!(did.after.iter().flatten().all(|v| *v == 12), "{what}: {:?}", did.after);
        assert!(!did.patch.contains("acme { struct Module"), "{what}: {}", did.patch);
        assert!(holds(did) && left_out(did).is_empty(), "{what}");
        says_what_no_run_checks(what, did);
    });
}

#[test]
fn a_dependency_that_is_not_read_stops_the_run() {
    module(&[&dep_command(UNKNOWN)]).every("left-out-stop", &[], |what, did| {
        stops_for(what, did, &[(DEP, "unsupported_flag: -fno-lifetime-dse")]);
    });
}

/// The option lines: option, commands, file of the first.
fn options(did: &Did) -> Vec<(&str, u64, &str)> {
    let end = "; the front end cannot read the option: go on with `--accept-unread`, or use a \
               front end that reads it";
    let lines = did.text.lines().filter_map(|l| l.strip_prefix("  option ")?.strip_suffix(end));
    lines
        .map(|line| {
            let (option, rest) = line.split_once(": ").unwrap();
            let (count, first) = rest.split_once(" command(s), the first ").unwrap();
            (option, count.parse().unwrap(), first)
        })
        .collect()
}

// One line for an option, however many commands have it. A command counts for
// each of its options, though the front end names the first alone.
#[test]
fn each_option_that_nobody_reads_is_one_line() {
    let command = |options: &str, file: &str| format!("g++-13 {options} -c @/other/{file}.cpp");
    let (first, second) = (UNKNOWN, "-fno-such-thing=1");
    let commands = [
        command(first, "a"),
        command(&format!("{first} {second}"), "b"),
        command(&format!("{second} -w {first} {first}"), "c"),
        command(second, "d"),
        "nvcc -c @/other/e.cu".to_owned(),
    ];
    let mut program = module(&commands.each_ref().map(String::as_str));
    for file in ["a.cpp", "b.cpp", "c.cpp", "d.cpp", "e.cu"] {
        program.files.push((format!("other/{file}").leak(), String::new()));
    }
    for mode in MODES {
        let what = format!("{mode:?}");
        let did = program.migrate("left-out-options", "c++23", mode);
        did.publishes_nothing(&what);
        assert!(did.text.contains("left_out_commands: 5 C++ command(s)"), "{}", did.text);
        let said = options(&did);
        let counts: Vec<_> = said.iter().map(|row| (row.0, row.1)).collect();
        assert_eq!(counts, [(first, 3), (second, 3)], "{what}: {}", did.text);
        assert!(said[0].2.ends_with("/other/a.cpp") && said[1].2.ends_with("/other/b.cpp"));
        // The other four are not named one by one; the summary has them all.
        assert!(did.text.contains("/other/e.cu (unsupported_language: .cu)\n"), "{}", did.text);
        assert!(!did.text.contains("c.cpp") && !did.text.contains("d.cpp"), "{}", did.text);
        assert_eq!(left_out(&did).len(), 5, "{what}");
    }
}

// The price of the user's word: nobody looks at that command, and the value
// changes.
#[test]
fn an_accepted_command_is_listed_and_its_program_changes() {
    module(&[&dep_command(UNKNOWN)]).every(
        "left-out-accept",
        &[ACCEPT, "@/dep/dep.cpp"],
        |what, did| {
            did.has_value(what, (12, 10));
            assert_eq!(did.code, 0, "{what}: {}", did.text);
            assert!(!holds(did), "{what}");
            let rows = left_out(did);
            let [(file, _, true)] = &rows[..] else { panic!("{what}: {rows:?}") };
            let line = format!("world: open; the command of {file} left out by the user's word (");
            assert!(did.text.contains(&line), "{what}: {}", did.text);
            says_what_no_run_checks(what, did);
        },
    );
}

// The world stays open for an accepted command. What the closed world alone
// lets through is then held back, however harmless the command is.
#[test]
fn an_accepted_command_leaves_the_checks_of_the_open_world() {
    let harmless = "g++-13 -fno-lifetime-dse -c @/other/x.cpp";
    let program = |unread: &[&str]| {
        let program = Program { unread: words(unread), ..library(NAMES_OWNED) };
        program.with("other/x.cpp", "int other_x() { return 1; }\n")
    };
    program(&[]).every("left-out-price", &[], |what, did| {
        assert!(holds(did) && did.after.is_some(), "{what}: {}", did.text);
    });
    let accept = [ACCEPT, "@/other/x.cpp"];
    program(&[harmless]).every("left-out-price-open", &accept, |what, did| {
        did.publishes_nothing(what);
        assert_ne!(get_str(&did.summary, "stop_reason"), Some("left_out_commands"), "{what}");
        let row = did.only(what, ("dep/dep.h", 3), "\"own/own.h\"", "/code/own/own.h");
        assert_eq!(get_str(row, "answer"), Some("refused"), "{what}");
    });
}

// The names of the option: as the database spells the file, a list, and one
// that fits no command that was left out.
#[test]
fn a_name_that_accepts_nothing_is_an_error() {
    let relative = "g++-13 -fno-lifetime-dse -c dep/dep.cpp";
    let harmless = "g++-13 -fno-lifetime-dse -c @/other/x.cpp";
    let program = module(&[relative, harmless])
        .with("other/x.cpp", "int other_x() { return 1; }\n")
        .with("some", "dep/dep.cpp\n")
        .with("all", "dep/dep.cpp\n\n@/other/../other/x.cpp\n");
    let both = [(DEP, "unsupported_flag"), ("other/x.cpp", "unsupported_flag")];
    let run = |name: &str, options: &[&str]| {
        program.migrate(&format!("left-out-name-{name}"), "c++20", &[&ENGINE, options].concat())
    };
    stops_for("none", &run("none", &[]), &both);
    for (name, options) in [
        ("list", &[ACCEPT, "@@/all"][..]),
        ("two", &[ACCEPT, "dep/dep.cpp", ACCEPT, "@/other/x.cpp"]),
    ] {
        let did = run(name, options);
        did.has_value(name, (12, 10));
        assert!(left_out(&did).iter().all(|row| row.2), "{name}: {}", did.text);
        assert!(
            did.text.contains("2 command(s) left out by the user's word, the first dep/dep.cpp (")
        );
    }
    let did = run("some", &[ACCEPT, "@@/some"]);
    assert_eq!(did.code, 1);
    assert_eq!(left_out(&did).iter().map(|row| row.2).collect::<Vec<_>>(), [true, false]);
    assert!(did.text.contains("left_out_commands: 1 C++ command(s)"), "{}", did.text);
    let mut stops = program;
    stops.stops = true;
    // The second is read, the third is no command.
    for (i, name) in ["dep.cpp", "@/code/m.cpp", "@/none.cpp"].into_iter().enumerate() {
        let options = [&ENGINE, &[ACCEPT, name][..]].concat();
        let did = stops.migrate(&format!("left-out-name-{i}"), "c++20", &options);
        let said = "names no C++ command that the plan left out";
        assert!(did.text.contains(said), "{name}: {}", did.text);
    }
}

// Commands that hold no C++ stop nothing, in whatever way they are refused.
#[test]
fn commands_of_other_languages_and_links_are_no_missing_build() {
    let commands = [
        "gcc -fno-lifetime-dse -c @/other/c.c",
        "clang -x c -fno-lifetime-dse -c @/other/c.in",
        "gcc -c @/other/a.S",
        "gcc -c @/other/a.sx",
        "gcc -fno-lifetime-dse -x assembler-with-cpp -c @/other/a.in",
        "nasm -f elf64 @/other/a.asm",
        "gfortran -c @/other/f.f90",
        "gfortran -c @/other/f.F90",
        "g++ -o program @/m.o @/libz.so.1.2 @/lib.a",
        "ar qc lib.a @/m.o @/n.o",
        "g++ -o program -lm",
        "g++ -E @/other/e.cpp",
    ];
    let mut program = library("");
    program.files.retain(|(file, _)| *file != DEP);
    program.library = None;
    program.unread = words(&commands);
    let main = "#include \"own/own.h\"\nint main() { return legacy::size(1); }\n";
    let mut program = program.full().with("code/m.cpp", main);
    for file in ["c.c", "c.in", "a.S", "a.sx", "a.in", "a.asm", "f.f90", "f.F90", "e.cpp"] {
        program.files.push((format!("other/{file}").leak(), String::new()));
    }
    program.every("left-out-others", &[], |what, did| {
        did.is_published(what, (4, 4));
        assert_eq!(did.code, 0, "{what}: {}", did.text);
        assert!(holds(did) && left_out(did).is_empty(), "{what}: {}", did.text);
        for line in ["2 Fortran", "2 C", "3 assembler"] {
            let line = format!("\n{line} command(s) not read, the first ");
            assert!(did.text.contains(&line), "{what}: {}", did.text);
        }
        says_what_no_run_checks(what, did);
    });
}

// A C++ source that went unread stops the run, however its command hides it.
#[test]
fn an_unread_cxx_source_stops_however_its_command_is_written() {
    for (i, (command, why)) in [
        ("g++ -fno-lifetime-dse -c @/other/x.c", "unsupported_flag"),
        ("gcc --driver-mode=g++ -fno-lifetime-dse -c @/other/x.c", "unsupported_flag"),
        ("gcc -x c++ -fno-lifetime-dse -c @/other/x.c", "unsupported_flag"),
        ("g++ -c @@/none.rsp @/other/x.cpp", "cannot read response file"),
        ("g++ -c @@/some.rsp @/other/x.cpp", "unsupported_flag"),
        ("g++ -c @/other/gone.cpp", "does not exist"),
        ("g++ @/m.o @/other/x.cpp", "several inputs"),
        // The first source is not there; the second is one that could be read.
        ("g++ -c @/other/gone.cpp @/other/x.cpp", "several inputs"),
        ("g++ @/m.o @/other/x", "several inputs"),
        ("clang++ -include-pch x.pch -c @/other/x.cpp", "-include-pch"),
        ("clang++ -fno-lifetime-dse -c @/other/x.cppm", "unsupported_flag"),
        ("clang++ -x objective-c++ -c @/other/x.mm", "objective-c++"),
        ("nvcc -c @/other/x.cu", ".cu"),
        // The same file in a command that is read, with other options.
        ("g++ -fno-lifetime-dse -DOTHER -c @/code/m.cpp", "unsupported_flag"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut program = module(&[command]).with("some.rsp", "-fno-lifetime-dse\n");
        for file in ["x", "x.c", "x.cpp", "x.cppm", "x.mm", "x.cu"] {
            program.files.push((format!("other/{file}").leak(), String::new()));
        }
        let did = program.migrate(&format!("left-out-hidden-{i}"), "c++20", &ENGINE);
        let file = command.rsplit("@/").next().unwrap();
        stops_for(command, &did, &[(file, why)]);
    }
}

// A command that is parsed with an error, or with a skipped include, was
// read: the rules of its reader hold it, not this one.
#[test]
fn a_command_that_is_read_with_an_error_is_not_left_out() {
    let program = |dep: &str| {
        let mut program = module(&[]).with(DEP, dep);
        program.unread = words(&[&dep_command("-w")]);
        program
    };
    let text = |line: &str| format!("{line}\n{DEP_MODULE_CPP}");
    let skipped = "#if __has_include(\"none.h\")\n#include \"none.h\"\n#endif";
    program(&text(skipped)).every("left-out-skips", &[], |what, did| {
        assert!(left_out(did).is_empty() && holds(did), "{what}: {}", did.text);
        assert!(did.after.iter().flatten().all(|v| *v == 12), "{what}: {:?}", did.after);
        assert!(!did.patch.contains("acme { struct Module"), "{what}: {}", did.patch);
    });
    // The build has a definition that this command lacks.
    let missing = "#ifndef BUILD\n#include \"none.h\"\n#endif";
    let mut program = program(&text(missing));
    program.library = Some(&["-DBUILD"]);
    program.every("left-out-error", &[], |what, did| {
        did.publishes_nothing(what);
        assert_eq!(did.code, 1, "{what}: {}", did.text);
        assert_eq!(get_str(&did.summary, "stop_reason"), Some("fold_error"), "{what}");
        assert!(left_out(did).is_empty(), "{what}: {}", did.text);
    });
}

// The build that no command shows: a stated limit, and every run says it.
#[test]
fn known_limit_a_source_outside_the_database_changes_the_program() {
    module(&[]).every("left-out-outside", &[], |what, did| {
        did.is_published(what, (12, 10));
        assert!(holds(did) && left_out(did).is_empty(), "{what}");
        says_what_no_run_checks(what, did);
    });
}

// The user does not claim the closed world: as before.
#[test]
fn the_open_world_publishes_beside_a_command_that_is_not_read() {
    module(&[&dep_command(UNKNOWN)]).every("left-out-open", OPEN, |what, did| {
        did.has_value(what, (12, 10));
        assert_eq!(did.code, 0, "{what}: {}", did.text);
        assert!(!holds(did) && left_out(did).is_empty(), "{what}");
        assert!(did.text.contains("\nworld: open\n"), "{what}: {}", did.text);
        says_what_no_run_checks(what, did);
    });
}

// The other two commands that answer do not stop: they name the command, end
// with 0, and the program changes.
#[test]
fn known_limit_rename_and_verify_answer_without_a_command_that_is_not_read() {
    let main = "\
namespace ns { __attribute__((noinline)) inline int f() { return 5; } }
int h();
int main() { return ns::f() + h(); }
";
    let dep = "\
namespace ns { __attribute__((noinline)) inline int g() { return 7; } }
int h() { return ns::g(); }
";
    let root = test_root("left-out-rename");
    let [src, post] = ["src", "post"].map(|dir| root.join(dir));
    let after = main.replace("f()", "g()");
    for (tree, main) in [(&src, main), (&post, &*after)] {
        fs::create_dir_all(tree.join("dep")).unwrap();
        fs::write(tree.join("m.cpp"), main).unwrap();
        fs::write(tree.join(DEP), dep).unwrap();
    }
    let at = src.display();
    let entry = |file: &str, flag: &str| {
        format!(
            "{{\"directory\": \"{at}\", \"file\": \"{at}/{file}\", \"arguments\": \
             [\"g++-13\", \"-std=c++23\"{flag}, \"-c\", \"{at}/{file}\"]}}"
        )
    };
    let unknown = format!(", \"{UNKNOWN}\"");
    let db = root.join("compile_commands.json");
    fs::write(&db, format!("[{}, {}]", entry("m.cpp", ""), entry(DEP, &unknown))).unwrap();
    let units: [(&str, &[&str]); 2] = [("m.cpp", &[]), (DEP, &[])];
    let taken =
        |tree: &Path| values(&root, tree, &units, "c++23", &[&["g++-14", "g++"], &["g++-13"]]);
    let store = root.join("store");
    let run = |words: &[&str], paths: &[(&str, &Path)]| {
        let mut args = os(words);
        for (flag, path) in paths {
            args.extend([(*flag).into(), path.into()]);
        }
        run_slip_env(&args, None)
    };
    let word = |text: &str, key: &str| {
        let line = text.lines().find_map(|l| l.strip_prefix(key)).unwrap();
        line.split([' ', ':']).next().unwrap().to_owned()
    };
    let says =
        format!("world: open; the command of {at}/{DEP} left out (unsupported_flag: {UNKNOWN})");
    let patch = root.join("patch");
    let (code, out, err) = run(
        &["rename", "--from", "ns::f", "--to", "g", "-j", "1"],
        &[
            ("--db", &db),
            ("--owned", &src.join("m.cpp")),
            ("--readonly", &src.join("dep")),
            ("--store", &store),
            ("--patch", &patch),
        ],
    );
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.lines().any(|l| l == says), "{out}");
    assert!(
        fs::read_to_string(&patch)
            .unwrap()
            .contains("+namespace ns { __attribute__((noinline)) inline int g()")
    );
    let (plan, declared) = (word(&out, "plan "), word(&out, "declared "));
    let (code, _, err) = run(&["parse", "--plan", &plan], &[("--store", &store)]);
    assert_eq!(code, 0, "{err}");
    let declared = store.join("declared").join(format!("{declared}.decl"));
    let (code, out, err) = run(
        &["verify", "--plan", &plan],
        &[("--store", &store), ("--declared", &declared), ("--root", &src), ("--post", &post)],
    );
    assert_eq!(code, 0, "{out}\n{err}");
    assert!(out.lines().any(|l| l == says) && out.contains("\nverdict verified\n"), "{out}");
    assert!(taken(&src).iter().all(|v| *v == 12) && taken(&post).iter().all(|v| *v == 10));
}
