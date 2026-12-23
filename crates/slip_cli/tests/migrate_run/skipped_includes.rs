//! Skipped `#include`s of read-only files, migrated end to end
//! (`spec/landed/verify/WP-242.md`, `spec/verify.md` §2.1 limit (iii)). A
//! read-only library `dep/` has a group that its own build enters and no
//! command of the run does. When that group includes an owned header, the
//! library's build reads the moved code, and no reader of the run says so.
//!
//! The programs whose answer is the point run at C++17, C++20 and C++23, in
//! the ordinary mode and with site ladders ([`Program::full`]). The others
//! vary only what the walk of one reader records, which neither changes, and
//! run once, at C++20. Each is built with the library's own source, and its
//! exit code is taken before and after the published change, with clang and,
//! where one is installed, g++.
use super::*;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const MODES: [&[&str]; 2] = [&[], &["--site-ladders", "--judge-rounds", "20"]];

const OWN_H: &str = "#pragma once\nnamespace legacy { int size(int v); }\n";
const OWN_CPP: &str = "#include \"own/own.h\"\nint legacy::size(int v) { return v + 3; }\n";
/// The program that calls the library.
const MAIN: &str = "#include \"own/own.h\"\n#include \"dep/dep.h\"\n\
                    int main() { return dep::call() + legacy::size(0); }\n";
/// The library's source: once `legacy::size(int)` has moved, its call takes
/// its own overload, with no diagnostic: 7 becomes 44.
const DEP_CPP: &str = "#include \"dep/dep.h\"\n\
                       namespace legacy { inline int size(long v) { return v + 40; } }\n\
                       int dep::call() { return legacy::size(1); }\n";
const FLAG_ON: &[&str] = &["-DDEP_USES_OWN=1"];

/// One program: the files beside `code/own/`, the flags of the owned
/// sources, and those of the library's own build.
struct Program<'a> {
    files: Vec<(&'a str, String)>,
    /// Flags of `code/m.cpp` and of `code/own/own.cpp`.
    flags: [&'a [&'a str]; 2],
    library: Option<&'a [&'a str]>,
    /// The library's own source is a reader of the run.
    listed: bool,
    /// Flags that the owned sources get in another configuration of the
    /// program, whose value is taken too; none when empty.
    other: &'a [&'a str],
    /// A second command of `code/m.cpp`, with those flags, is in the run.
    other_listed: bool,
    rebuilt: &'a [&'a str],
    /// Every standard and mode.
    full: bool,
}

/// `dep/dep.h` whose first lines are `skipped`, and the library's source.
fn library(skipped: &str) -> Program<'static> {
    let dep_h = format!("#pragma once\n{skipped}namespace dep {{ int call(); }}\n");
    Program {
        files: vec![
            ("code/m.cpp", MAIN.to_owned()),
            ("dep/dep.h", dep_h),
            ("dep/dep.cpp", DEP_CPP.to_owned()),
        ],
        flags: [&[], &[]],
        library: Some(FLAG_ON),
        listed: false,
        other: &[],
        other_listed: false,
        rebuilt: &[],
        full: false,
    }
}

const NAMES_OWNED: &str = "#if DEP_USES_OWN\n#include \"own/own.h\"\n#endif\n";

/// What one migration did.
struct Did {
    summary: Value,
    text: String,
    patch: String,
    before: Vec<i32>,
    /// The exit codes after it; `None` when nothing was published.
    after: Option<Vec<i32>>,
    /// The same of the other configuration.
    other_before: Vec<i32>,
    other_after: Option<Vec<i32>>,
}

/// The program's exit code by clang, and by g++ where there is one.
fn values(root: &Path, src: &Path, units: &[(&str, &[&str])], std: &str) -> Vec<i32> {
    let clang = |link: bool| {
        let oracle = oracle::oracle();
        if link { oracle.link() } else { oracle.compile() }
    };
    let gxx = oracle::find_subject(&["g++-14", "g++"]);
    let gxx = gxx.as_ref().map(|gxx| {
        move |_| {
            let mut c = gxx.command();
            // It starts the assembler and the linker by name.
            c.env("PATH", std::env::var_os("PATH").unwrap());
            c
        }
    });
    let mut out = vec![value(root, src, units, std, &clang)];
    out.extend(gxx.map(|gxx| value(root, src, units, std, &gxx)));
    out
}

fn value(
    root: &Path,
    src: &Path,
    units: &[(&str, &[&str])],
    std: &str,
    compiler: &dyn Fn(bool) -> std::process::Command,
) -> i32 {
    let run = |mut c: std::process::Command| {
        let out = c.output().unwrap();
        assert!(out.status.success(), "{std}: {}", String::from_utf8_lossy(&out.stderr));
    };
    let mut link = compiler(true);
    for (i, (file, flags)) in units.iter().enumerate() {
        let object = root.join(format!("{i}.o"));
        let mut c = compiler(false);
        c.arg(format!("-std={std}")).arg("-w").args(*flags);
        c.arg("-I").arg(src.join("code")).arg("-I").arg(src);
        c.arg("-c").arg(src.join(file)).arg("-o").arg(&object);
        run(c);
        link.arg(object);
    }
    let program = root.join("program");
    link.arg("-o").arg(&program);
    run(link);
    proc::program(program).status().unwrap().code().unwrap()
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (path, at) = (entry.path(), to.join(entry.file_name()));
        if entry.file_type().unwrap().is_dir() {
            copy_tree(&path, &at);
        } else {
            fs::copy(&path, &at).unwrap();
        }
    }
}

impl Program<'_> {
    fn with(mut self, file: &'static str, text: &str) -> Self {
        self.files.retain(|(f, _)| *f != file);
        self.files.push((file, text.to_owned()));
        self
    }

    /// Migrates `legacy` to `acme` once.
    fn migrate(&self, name: &str, std: &str, options: &[&str]) -> Did {
        let root = test_root(&format!("skipped-includes-{name}"));
        let src = root.join("src");
        let own = [("code/own/own.h", OWN_H.to_owned()), ("code/own/own.cpp", OWN_CPP.to_owned())];
        for (file, text) in own.iter().chain(&self.files) {
            let path = src.join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            if let Some(target) = text.strip_prefix("-> ") {
                std::os::unix::fs::symlink(target, path).unwrap();
            } else {
                fs::write(path, text).unwrap();
            }
        }
        let mut units = vec![("code/m.cpp", self.flags[0]), ("code/own/own.cpp", self.flags[1])];
        units.extend(self.library.map(|flags| ("dep/dep.cpp", flags)));
        let other = [self.flags[0], self.other].concat();
        let mut other_units = units.clone();
        other_units[0].1 = &other;
        let second = self.other_listed.then_some(other_units[0]);
        let word = |s: &str| format!("\"{s}\"");
        let entries: Vec<String> = units
            .iter()
            .filter(|(file, _)| self.listed || !file.starts_with("dep/"))
            .chain(&second)
            .map(|(file, flags)| {
                let at = src.to_str().unwrap();
                let compiler = oracle::oracle().as_command_word().to_str().unwrap();
                let mut argv = vec![word(compiler), word(&format!("-std={std}"))];
                argv.extend([word(&format!("-I{at}/code")), word(&format!("-I{at}"))]);
                argv.extend(flags.iter().map(|f| word(f)));
                argv.extend([word("-c"), word(&format!("{at}/{file}"))]);
                format!(
                    "{{\"directory\": \"{at}\", \"file\": \"{at}/{file}\", \"arguments\": [{}]}}",
                    argv.join(", ")
                )
            })
            .collect();
        let db = root.join("compile_commands.json");
        fs::write(&db, format!("[{}]", entries.join(",\n"))).unwrap();
        let both = |src: &Path| {
            let other = !self.other.is_empty();
            let other = other.then(|| values(&root, src, &other_units, std));
            (values(&root, src, &units, std), other.unwrap_or_default())
        };
        let (before, other_before) = both(&src);
        let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
        args.extend(os(options));
        let [patch, vfs, summary] = ["patch", "vfs", "summary"].map(|f| root.join(f));
        for (flag, path) in [
            ("--db", &db),
            ("--owned", &src.join("code")),
            ("--readonly", &src.join("dep")),
            ("--store", &root.join("store")),
            ("--summary", &summary),
            ("--relative-to", &src),
            ("--vfs", &vfs),
            ("--patch", &patch),
        ] {
            args.extend([flag.into(), path.into()]);
        }
        for path in self.rebuilt {
            args.extend(["--rebuilt".into(), src.join(path).into()]);
        }
        let (code, out, err) = run_slip_env(&args, Some("1"));
        let text = format!("{out}\n{err}");
        assert!(code == 0 || code == 1, "{name} {std}: {code}\n{text}");
        let summary = json::parse(&fs::read(summary).unwrap()).unwrap();
        let patch = fs::read_to_string(patch).unwrap_or_default();
        let published = (!patch.is_empty()).then(|| {
            let post = root.join("post");
            copy_tree(&src, &post);
            let vfs = json::parse(&fs::read(&vfs).unwrap()).unwrap();
            for dir in vfs.get("roots").and_then(Value::as_array).unwrap() {
                let to = Path::new(get_str(dir, "name").unwrap()).strip_prefix(&src).unwrap();
                for file in dir.get("contents").and_then(Value::as_array).unwrap() {
                    let to = post.join(to).join(get_str(file, "name").unwrap());
                    fs::copy(get_str(file, "external-contents").unwrap(), to).unwrap();
                }
            }
            both(&post)
        });
        let (after, other_after) = published.unzip();
        Did { summary, text, patch, before, after, other_before, other_after }
    }

    fn full(mut self) -> Self {
        self.full = true;
        self
    }

    /// Its runs under `options`.
    fn every(&self, name: &str, options: &[&str], check: impl Fn(&str, &Did)) {
        let (standards, modes) =
            if self.full { (&STANDARDS[..], &MODES[..]) } else { (&["c++20"][..], &MODES[..1]) };
        for std in standards {
            for mode in modes {
                let what = format!("{name} {std} {mode:?} {options:?}");
                check(&what, &self.migrate(name, std, &[mode, options].concat()));
            }
        }
    }

    /// Published, every reader accepted, and the program's value is `after`.
    /// Returns nothing said of an owned file.
    fn published(&self, name: &str, options: &[&str], values: (i32, i32)) {
        self.every(name, options, |what, did| {
            did.is_published(what, values);
            assert!(named(&did.summary).is_empty(), "{what}: {}", did.text);
        });
    }

    /// Not published, because the include `written` in `file` at `line`
    /// names `target` (empty: a macro); the run says so and names the way
    /// out.
    fn refused(&self, name: &str, (file, line): (&str, u64), written: &str, target: &str) {
        self.every(name, &[], |what, did| {
            assert!(did.after.is_none(), "{what}: published\n{}", did.patch);
            assert_eq!(did.patch, "", "{what}");
            let row = did.only(what, (file, line), written, target);
            assert_eq!(get_str(row, "answer"), Some("refused"), "{what}");
            assert_eq!(get_str(&did.summary, "stop_reason"), Some("unattributed_ownership"));
            let place = format!("/{file}:{line}:");
            assert!(did.text.contains(&format!("skipped include {written} at ")), "{}", did.text);
            assert!(did.text.contains(&place) && did.text.contains(target), "{}", did.text);
            assert!(did.text.contains("(`--closed-world`)"), "{}", did.text);
            assert!(did.text.contains("put it there first"), "{}", did.text);
        });
    }
}

/// The rows of the summary's `skipped_includes`.
fn named(summary: &Value) -> &[Value] {
    summary
        .get("skipped_includes")
        .and_then(|s| s.get("named"))
        .and_then(Value::as_array)
        .unwrap_or_default()
}

impl Did {
    /// Published, with every reader accepted.
    fn is_published(&self, what: &str, values: (i32, i32)) {
        self.has_value(what, values);
        assert_eq!(self.unverified(), Some(0), "{what}: {}", self.text);
    }

    /// Published; the program's values before and after.
    fn has_value(&self, what: &str, (before, after): (i32, i32)) {
        let text = &self.text;
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("refusal_free"), "{what}: {text}");
        assert!(self.before.iter().all(|v| *v == before), "{what}: {:?}", self.before);
        let values = self.after.as_ref().unwrap_or_else(|| panic!("{what}: {text}"));
        assert!(values.iter().all(|v| *v == after), "{what}: {values:?}");
        assert!(self.patch.contains("namespace acme"), "{what}: {}", self.patch);
    }

    /// The readers the last publication gate did not accept.
    fn unverified(&self) -> Option<u64> {
        get_u64(rounds_of(&self.summary).last()?.get("publication")?, "unverified")
    }

    /// The one skipped include the summary names.
    fn only(&self, what: &str, at: (&str, u64), written: &str, target: &str) -> &Value {
        let [row] = named(&self.summary) else { panic!("{what}: {}", self.text) };
        assert!(get_str(row, "file").unwrap().ends_with(&format!("/{}", at.0)), "{what}: {row:?}");
        assert_eq!(get_u64(row, "line"), Some(at.1), "{what}: {row:?}");
        assert_eq!(get_str(row, "written"), Some(written), "{what}");
        let said = get_str(row, "target");
        assert_eq!(said.is_none(), target.is_empty(), "{what}: {row:?}");
        assert!(said.unwrap_or_default().ends_with(target), "{what}: {row:?}");
        row
    }
}

const TYPEINFO: &str = "#pragma once\n#if DEP_EXTRA\n#include <typeinfo>\n#endif\n\
                        namespace dep { inline int twice(int v) { return 2 * v; } }\n";

/// A program whose library has a header alone.
fn header_only(dep_h: &str) -> Program<'static> {
    let main = "#include \"own/own.h\"\n#include \"dep/dep.h\"\n\
                int main() { return dep::twice(legacy::size(1)); }\n";
    let files = vec![("code/m.cpp", main.to_owned()), ("dep/dep.h", dep_h.to_owned())];
    Program { files, library: None, ..library("") }
}

// A group that includes a system header says nothing of owned code, whether
// a command names its macro or not.
#[test]
fn a_skipped_include_of_a_system_header_stops_nothing() {
    header_only(TYPEINFO).full().published("system", &[], (8, 8));
    let flags: [&[&str]; 2] = [&["-DDEP_EXTRA=0"]; 2];
    let flagged = || Program { flags, ..header_only(TYPEINFO) };
    flagged().full().published("system-flag", &[], (8, 8));
    flagged().published("system-flag", &["--closed-world"], (8, 8));
}

// The library's own build is not in the run: with and without the macro on
// an owned command the change is refused, and the row names the include.
#[test]
fn a_skipped_include_of_an_owned_header_stops_the_change() {
    let at = ("dep/dep.h", 3);
    for flags in [&[][..], &["-DDEP_USES_OWN=0"], &["-UDEP_USES_OWN"]] {
        let program = Program { flags: [flags; 2], ..library(NAMES_OWNED) };
        let program = if flags == ["-UDEP_USES_OWN"] { program } else { program.full() };
        program.refused("owned", at, "\"own/own.h\"", "/code/own/own.h");
    }
}

/// The owned header behind a macro.
const MACRO_OPERAND: &str =
    "#if DEP_USES_OWN\n#define DEP_OWN \"own/own.h\"\n#include DEP_OWN\n#endif\n";

// The front end names no file for a macro operand, so it may be an owned
// one, and here it is: refused, with and without the macro on an owned
// command.
#[test]
fn a_skipped_include_of_a_macro_stops_the_change() {
    for flags in [&[][..], &["-DDEP_USES_OWN=0"]] {
        let program = Program { flags: [flags; 2], ..library(MACRO_OPERAND) };
        program.full().refused("macro", ("dep/dep.h", 4), "DEP_OWN", "");
    }
}

/// The library's own build includes a system header through a macro.
fn harmless_macro(flags: &'static [&'static str], listed: bool) -> Program<'static> {
    let skipped = "#if DEP_MORE\n#define DEP_STD <typeinfo>\n#include DEP_STD\n#endif\n";
    let program = library(skipped)
        .with("dep/dep.cpp", "#include \"dep/dep.h\"\nint dep::call() { return 5; }\n");
    Program { flags: [flags; 2], library: Some(&["-DDEP_MORE=1"]), listed, ..program }
}

// Known cost: the same include of a header that has nothing to do with the
// owned code stops a right change, since the record does not say which file
// the macro names. The library's build in the run does not settle it either:
// another build may set the macro. The way out is the closed world.
#[test]
fn known_cost_a_harmless_skipped_include_of_a_macro_stops_a_right_change() {
    for flags in [&[][..], &["-DDEP_MORE=0"]] {
        harmless_macro(flags, false).refused("macro-harmless", ("dep/dep.h", 4), "DEP_STD", "");
    }
    harmless_macro(&[], true).refused("macro-listed", ("dep/dep.h", 4), "DEP_STD", "");
    for listed in [false, true] {
        harmless_macro(&[], listed).every("macro-closed", &["--closed-world"], |what, did| {
            did.has_value(what, (8, 8));
            let row = did.only(what, ("dep/dep.h", 4), "DEP_STD", "");
            assert_eq!(get_str(row, "answer"), Some("closed world declared"), "{what}");
            // The library's build takes the include. A read-only file that
            // reads a macro operand leaves its reader unverified by itself
            // (`spec/verify.md` §2.1 (g)), and the row is carried.
            assert_eq!(did.unverified(), Some(u64::from(listed)), "{what}: {}", did.text);
        });
    }
}

// The value that changes, 7 to 44, belongs to a configuration that the run
// does not contain and that the user declared absent. The summary lists the
// include by file and line, with the macro's name for a macro operand, so that
// the user can see what the declaration covered.
#[test]
fn a_change_in_a_configuration_declared_absent_is_published_and_its_include_listed() {
    for (skipped, line, written, target) in
        [(NAMES_OWNED, 3, "\"own/own.h\"", "/code/own/own.h"), (MACRO_OPERAND, 4, "DEP_OWN", "")]
    {
        library(skipped).full().every("closed", &["--closed-world"], |what, did| {
            did.is_published(what, (7, 44));
            let row = did.only(what, ("dep/dep.h", line), written, target);
            assert_eq!(get_str(row, "answer"), Some("closed world declared"));
            assert_eq!(get_u64(row, "observers"), Some(1));
            assert!(did.text.contains("closed world declared"), "{}", did.text);
            assert!(!did.text.contains("put it there first"), "{}", did.text);
        });
    }
}

/// A program of two configurations: `code/m.cpp` as it is, and with
/// `-DDEP_USES_OWN=1`, where `dep/dep.h` takes its `skipped` lines.
fn two_configurations(skipped: &str, dep_h: &str, main: &str) -> Program<'static> {
    let dep_h = format!("#pragma once\n{skipped}{dep_h}");
    Program { library: None, other: FLAG_ON, ..library("") }
        .with("dep/dep.h", &dep_h)
        .with("code/m.cpp", main)
}

// A configuration that the run holds, here a second command that sets the
// macro, is judged as any other reader. The declared closed world lifts the
// row of the reader that skips the include, not the judgement of the one
// that enters it. Left out of the run, the first program is published with
// that configuration changed from 4 to 41.
#[test]
fn a_configuration_in_the_run_is_judged_closed_world_or_not() {
    let is = |all: &[i32], value: i32| !all.is_empty() && all.iter().all(|&v| v == value);
    // The call takes the library's overload once the owned one has moved.
    let calls = "namespace legacy { inline int size(long v) { return v + 40; } }\n\
                 namespace dep { inline int call() { return legacy::size(1); } }\n";
    let calling = "#include \"dep/dep.h\"\nint main() { return dep::call(); }\n";
    // Once `legacy` is `acme`, `g(1)` takes the other `g`.
    let hides = "#include \"dep/dep.h\"\n#if DEP_USES_OWN\n\
                 namespace acme { inline int g(int) { return 50; } }\n\
                 namespace legacy {\ninline int g(long) { return 7; }\n\
                 template <class T> int h(T t) { return g(t); }\n}\n\
                 int main() { return legacy::h(1); }\n\
                 #else\nint main() { return 5; }\n#endif\n";
    for skipped in [NAMES_OWNED, MACRO_OPERAND] {
        for (dep_h, main, values) in [(calls, calling, (41, 4)), ("", hides, (5, 7))] {
            let held = |name: &str, options: &[&str], full: bool| {
                let program = two_configurations(skipped, dep_h, main);
                let program = Program { other_listed: true, full, ..program };
                program.every(name, options, |what, did| {
                    assert!(is(&did.before, values.0), "{what}: {:?}", did.before);
                    assert!(is(&did.other_before, values.1), "{what}: {:?}", did.other_before);
                    assert!(did.after.is_none() && did.patch.is_empty(), "{what}: {}", did.patch);
                });
            };
            held("held-open", &[], false);
            held("held-closed", &["--closed-world"], dep_h.is_empty());
        }
        let left_out = two_configurations(skipped, calls, calling);
        left_out.every("left-out", &["--closed-world"], |what, did| {
            did.is_published(what, (41, 41));
            assert!(is(&did.other_before, 4), "{what}: {:?}", did.other_before);
            assert!(is(did.other_after.as_ref().unwrap(), 41), "{what}: {:?}", did.other_after);
            assert_eq!(named(&did.summary).len(), 1, "{what}");
        });
    }
}

const MORE_OF_MACRO: &str =
    "#if DEP_USES_OWN\n#define DEP_MORE \"more.h\"\n#include DEP_MORE\n#endif\n";

/// Both configurations of `code/m.cpp`, each a command of the run.
fn both_listed(skipped: &str) -> Program<'static> {
    let main = "#include \"own/own.h\"\n#include \"dep/dep.h\"\n\
                int main() { return legacy::size(DEP_USES_OWN); }\n";
    let program = Program {
        library: None,
        flags: [&["-DDEP_USES_OWN=0"], &[]],
        other: &["-UDEP_USES_OWN", "-DDEP_USES_OWN=1"],
        other_listed: true,
        ..library(skipped)
    };
    program.with("code/m.cpp", main).with("dep/more.h", "#pragma once\n")
}

// The right twin: both configurations keep their values and both commands
// are in the run. An older rule leaves the reader that takes the include of a
// macro not verified (`spec/verify.md` §2.1 (g)); it is compared all the same.
#[test]
fn a_right_change_is_published_for_both_configurations_in_the_run() {
    let more = "#if DEP_USES_OWN\n#include \"more.h\"\n#endif\n";
    let runs: [(&str, &[&str], u64); 3] =
        [(more, &[], 0), (more, &["--closed-world"], 0), (MORE_OF_MACRO, &["--closed-world"], 1)];
    for (skipped, options, unverified) in runs {
        both_listed(skipped).every("held-right", options, |what, did| {
            did.has_value(what, (3, 3));
            assert_eq!(did.unverified(), Some(unverified), "{what}: {}", did.text);
            assert!(did.other_before.iter().all(|&v| v == 4), "{what}");
            assert_eq!(did.other_after.as_ref(), Some(&did.other_before), "{what}");
        });
    }
}

// The same readers with site ladders, where a run publishes only an image of
// which verify accepts every reader (`spec/landed/migrate/WP-477.md`). The
// library's own source reads no name that moves, so it is accepted. The second
// command of `code/m.cpp` reads one: the change is right and withheld, and the
// summary names the reader.
#[test]
fn known_cost_with_ladders_a_moved_reader_that_takes_the_include_of_a_macro_withholds() {
    let ladders = ["--closed-world", "--site-ladders", "--judge-rounds", "20"];
    let runs = [
        ("not-listed", harmless_macro(&[], false), Some(0)),
        ("library", harmless_macro(&[], true), Some(1)),
        ("command", both_listed(MORE_OF_MACRO), None),
    ];
    for (name, program, published) in runs {
        for std in STANDARDS {
            let did = program.migrate(name, std, &ladders);
            let what = format!("{name} {std}");
            if let Some(unverified) = published {
                did.has_value(&what, (8, 8));
                assert_eq!(did.unverified(), Some(unverified), "{what}: {}", did.text);
                assert!(did.summary.get("not_accepted").is_none(), "{what}: {}", did.text);
                continue;
            }
            assert!(did.after.is_none() && did.patch.is_empty(), "{what}: {}", did.patch);
            let stop = get_str(&did.summary, "stop_reason");
            assert_eq!(stop, Some("reader_not_accepted"), "{what}: {}", did.text);
            let list = did.summary.get("not_accepted").unwrap();
            let readers = list.get("readers").and_then(Value::as_array).unwrap();
            let [reader] = readers else { panic!("{what}: {list:?}") };
            let main = get_str(reader, "main").unwrap();
            assert!(main.ends_with("/code/m.cpp"), "{what}: {reader:?}");
        }
    }
}

// The library's build in the run reads the group itself and stops the
// change, closed world or not.
#[test]
fn the_librarys_own_build_in_the_run_judges_the_group() {
    for options in [&[][..], &["--closed-world"]] {
        let program = Program { listed: true, ..library(NAMES_OWNED) };
        program.every("listed", options, |what, did| {
            assert!(did.after.is_none(), "{what}: {}", did.patch);
            assert_eq!(did.patch, "", "{what}");
        });
    }
}

// Whatever skips the group, and however the owned header is written: each
// include below is a row of its own.
#[test]
fn an_owned_header_is_named_through_every_form_of_group_and_operand() {
    let skipped = "\
#if 0
#include \"own/own.h\"
#endif
#if __cplusplus < 201103L || DEP_USES_OWN
#include <own/own.h>
#endif
#ifndef DEP_USES_OWN
#else
#if 1
#include \"own/own.h\"
#endif
#endif
#if DEP_USES_OWN
#ifdef __cplusplus
#if 1
#include \"own/own.h\"
#endif
#endif
#endif
#if DEP_USES_OWN && __has_include(\"own/own.h\")
#include \"own/own.h\"
#endif
#if DEP_USES_OWN
#include \"../code/own/../own/./own.h\"
#endif
#if DEP_USES_OWN
#include_next <own/own.h>
#endif
#if DEP_USES_OWN
#include \"own.h\"
#endif
";
    // No directory of these commands leads to the last two: only the name
    // says it.
    let written = [
        (3, "\"own/own.h\"", true),
        (6, "<own/own.h>", true),
        (11, "\"own/own.h\"", true),
        (17, "\"own/own.h\"", true),
        (22, "\"own/own.h\"", true),
        (25, "\"../code/own/../own/./own.h\"", true),
        (28, "<own/own.h>", false),
        (31, "\"own.h\"", false),
    ];
    header_library(skipped).every("forms", &[], |what, did| {
        assert!(did.after.is_none(), "{what}: {}", did.patch);
        let rows = named(&did.summary);
        let said = |row: &Value| {
            assert!(get_str(row, "target").unwrap().ends_with("/code/own/own.h"), "{row:?}");
            assert_eq!(get_str(row, "answer"), Some("refused"), "{what}");
            let written = get_str(row, "written").unwrap().to_owned();
            let found = row.get("found") == Some(&Value::Bool(true));
            (get_u64(row, "line").unwrap(), written, found)
        };
        let expected = written.map(|(line, name, found)| (line, name.to_owned(), found));
        assert_eq!(rows.iter().map(said).collect::<Vec<_>>(), expected, "{what}");
    });
}

/// [`library`] whose call is inline in the header, with no source.
fn header_library(skipped: &str) -> Program<'static> {
    header_only(&format!(
        "#pragma once\n{skipped}namespace dep {{ inline int twice(int v) {{ return 2 * v; }} }}\n"
    ))
}

// The owned header behind a symbolic link in the library, and behind a
// second read-only header that every reader enters.
#[test]
fn an_owned_header_is_named_through_a_link_and_a_second_header() {
    library("#if DEP_USES_OWN\n#include \"alias.h\"\n#endif\n")
        .with("dep/alias.h", "-> ../code/own/own.h")
        .refused("link", ("dep/dep.h", 3), "\"alias.h\"", "own.h");
    library("#include \"more.h\"\n")
        .with("dep/more.h", "#pragma once\n#if DEP_USES_OWN\n#include \"own/own.h\"\n#endif\n")
        .refused("second", ("dep/more.h", 3), "\"own/own.h\"", "/code/own/own.h");
}

// A header the build makes.
#[test]
fn a_rebuilt_header_counts_as_owned() {
    let skipped = "#if DEP_USES_OWN\n#include \"gen/api.h\"\n#include \"own/own.h\"\n#endif\n";
    let gen_only = "#if DEP_USES_GEN\n#include \"gen/api.h\"\n#endif\n";
    let made = Program { rebuilt: &["gen/api.h"], ..header_library(gen_only) }
        .with("gen/api.h", "#include \"own/own.h\"\n");
    made.refused("rebuilt", ("dep/dep.h", 3), "\"gen/api.h\"", "/gen/api.h");
    // Both, in one group: each is named.
    Program { rebuilt: &["gen/api.h"], ..library(skipped) }.with("gen/api.h", "").every(
        "rebuilt-both",
        &[],
        |what, did| {
            assert!(did.after.is_none(), "{what}: {}", did.patch);
            assert_eq!(named(&did.summary).len(), 2, "{what}: {}", did.text);
        },
    );
}

// An owned file that a read-only file enters is judged as owned code: what it
// skips itself is no row, and a skipped include of it is one.
#[test]
fn an_owned_header_entered_through_the_library_is_still_owned() {
    let main = "#include \"own/own.h\"\n#include \"dep/dep.h\"\n\
                int main() { return dep::twice(legacy::size(1)); }\n";
    let hook = "#pragma once\n#if HOOK_MORE\n#include \"own/own.h\"\n#endif\n";
    header_library("#include \"own/hook.h\"\n")
        .with("code/m.cpp", main)
        .with("code/own/hook.h", hook)
        .published("tainted", &[], (8, 8));
    header_library("#include \"own/hook.h\"\n#if 0\n#include \"own/hook.h\"\n#endif\n")
        .with("code/own/hook.h", hook)
        .refused("tainted-target", ("dep/dep.h", 4), "\"own/hook.h\"", "/code/own/hook.h");
}

// A name no command finds: a row only when an owned file ends with it, by
// whole path components. The second is known noise: no build of this library
// reads the owned `config.h`, and the run cannot know it.
#[test]
fn a_header_that_is_not_found_counts_by_the_owned_files_of_its_name() {
    let skipped = "#ifdef HAVE_CONFIG_H\n#include \"config.h\"\n#endif\n";
    header_library(skipped).published("missing", &[], (8, 8));
    header_library(skipped)
        .with("code/own/myconfig.h", "")
        .with("code/own/config.hpp", "")
        .published("missing-other", &[], (8, 8));
    header_library(skipped).with("code/own/config.h", "").every(
        "missing-owned",
        &[],
        |what, did| {
            assert!(did.after.is_none(), "{what}: {}", did.patch);
            let row = did.only(what, ("dep/dep.h", 3), "\"config.h\"", "/code/own/config.h");
            assert_eq!(row.get("found"), Some(&Value::Bool(false)), "{what}");
            assert!(did.text.contains(" is not found and may name owned "), "{}", did.text);
        },
    );
}

// The toolchain's own headers skip such names too: `<config.h>` in
// libstdc++'s `gthr-default.h`, which this header reads. It asks for a file
// of the toolchain's build, not for the owned one.
#[test]
fn a_header_of_the_toolchain_does_not_ask_for_an_owned_file() {
    let main = "#include <ext/atomicity.h>\n#include \"own/own.h\"\n#include \"dep/dep.h\"\n\
                int main() { return dep::twice(legacy::size(1)); }\n";
    header_library("").with("code/m.cpp", main).with("code/own/config.h", "").published(
        "toolchain",
        &[],
        (8, 8),
    );
}

// A command that takes the group reads the owned header itself: no row. A
// second reader that skips it is refused.
#[test]
fn a_reader_that_takes_the_include_has_no_row() {
    let on: &[&str] = &["-DDEP_USES_OWN=1"];
    let skipped = "#if DEP_USES_OWN\n#include \"own/hook.h\"\n#endif\n";
    let hook = ("code/own/hook.h", "#pragma once\n#define OWN_HOOK 1\n");
    let program = || Program { flags: [on, &[]], ..header_library(skipped) }.with(hook.0, hook.1);
    program().published("taken", &[], (8, 8));
    let own = "#include \"own/own.h\"\n#include \"dep/dep.h\"\n\
               int legacy::size(int v) { return v + 3; }\n";
    program().with("code/own/own.cpp", own).every("disagree", &[], |what, did| {
        assert!(did.after.is_none(), "{what}: {}", did.patch);
        let row = did.only(what, ("dep/dep.h", 3), "\"own/hook.h\"", "/code/own/hook.h");
        assert_eq!(get_u64(row, "observers"), Some(1), "{what}");
        assert!(get_str(row, "first").unwrap().ends_with("/code/own/own.cpp"), "{what}");
    });
}

// A malformed operand names no file in any build, and the front end's record
// tells it from a macro: it stops nothing.
#[test]
fn a_malformed_operand_stops_nothing() {
    let flags: [&[&str]; 2] = [&["-DDEP_EXTRA=0"]; 2];
    for (name, operand) in [("empty", ""), ("open", " \"own/own.h"), ("paren", " (DEP_OWN)")] {
        let skipped = format!("#if DEP_EXTRA\n#include{operand}\n#endif\n");
        Program { flags, ..header_library(&skipped) }.every(name, &[], |what, did| {
            did.is_published(what, (8, 8));
            assert_eq!(did.summary.get("skipped_includes"), None, "{what}");
        });
    }
}

// Known limit (`spec/landed/verify/WP-242.md`): a read-only header that no
// reader enters and that includes owned code. Published, wrong, with the
// header named in the summary.
#[test]
fn known_wrong_an_unread_header_that_includes_owned_code_is_only_counted() {
    library("#if DEP_USES_OWN\n#include \"more.h\"\n#endif\n")
        .with("dep/more.h", "#include \"own/own.h\"\n")
        .every("unread", &[], |what, did| {
            did.is_published(what, (7, 44));
            let said = did.summary.get("skipped_includes").unwrap();
            let files = said.get("unread_files").and_then(Value::as_array).unwrap();
            let [Value::Str(file)] = files else { panic!("{files:?}") };
            assert!(file.ends_with("/dep/more.h"), "{what}: {file}");
        });
}
