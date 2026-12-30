//! `spec/model.md` §8 and §8.4: `parse_observer` and `parse_observer_with`,
//! one observer through Kiln's front-end library entry to its shard. Each
//! test names the paragraph of §8.4 it covers ("the run", "outcome",
//! "inputs", "counters"); the parity test compares every fixture with the
//! parse task of WP-010 (`support::oracle`).

mod common;
mod support;

use common::proc;

use std::path::{Path, PathBuf};

use slip_cdb::check::FrontEndCheck;
use slip_kiln::kiln::ast::decl::DeclKind;
use slip_kiln::kiln::source::FileOrigin;
use slip_kiln::{KilnCheck, ParseOptions, Unit, parse_observer, parse_observer_with};
use slip_model::hash::content_digest;
use slip_model::{Command, Digest, FileRef, Language, Observer, Origin, Phase, Shard, Status};

/// A fixture directory, removed on drop, and a directory beside it for the
/// oracle's dependency file.
struct Fixture {
    root: PathBuf,
    oracle: PathBuf,
    _scratch: case_scratch::Scratch,
}

impl Fixture {
    fn new(name: &str) -> Fixture {
        let base =
            case_scratch::Scratch::from_root(common::work_root, &format!("slip-kiln-parse-{name}"))
                .unwrap()
                .canonicalized()
                .unwrap();
        std::fs::create_dir_all(base.join("work")).unwrap();
        std::fs::create_dir_all(base.join("oracle")).unwrap();
        Fixture { root: base.join("work"), oracle: base.join("oracle"), _scratch: base }
    }

    fn write(&self, rel: &str, text: &str) -> PathBuf {
        self.write_bytes(rel, text.as_bytes())
    }

    fn write_bytes(&self, rel: &str, bytes: &[u8]) -> PathBuf {
        let p = self.root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn observer(&self, dir: &str, argv: &[&str]) -> Observer {
        observer(&self.root.join(dir), argv)
    }

    /// Parses `argv` in `dir` (relative to the root); checks the shard's
    /// invariants and that `KilnCheck` agrees with the parse.
    fn parse(&self, dir: &str, argv: &[&str]) -> Shard {
        let o = self.observer(dir, argv);
        let shard = parse_observer(&o, Phase::Map, 3).expect("parse_observer");
        // Every shard satisfies the format's invariants (spec/model.md §8).
        shard.validate().expect("a valid shard");
        assert_agrees(&o.command, &shard);
        shard
    }

    /// What the parse task of WP-010 gave the same observer.
    fn old(&self, dir: &str, argv: &[&str]) -> (case_scratch::Scratch, Shard) {
        let o = self.observer(dir, argv);
        let scratch = case_scratch::Scratch::new(&self.oracle, "oracle").unwrap();
        let shard = support::oracle::old_shard(&o, Phase::Map, 3, &scratch).expect("the oracle");
        (scratch, shard)
    }

    /// The root's entries, recursively, sorted.
    fn entries(&self) -> Vec<PathBuf> {
        fn walk(dir: &Path, out: &mut Vec<PathBuf>) {
            for e in std::fs::read_dir(dir).unwrap() {
                let p = e.unwrap().path();
                out.push(p.clone());
                if p.is_dir() && !p.is_symlink() {
                    walk(&p, out);
                }
            }
        }
        let mut out = Vec::new();
        walk(&self.root, &mut out);
        out.sort();
        out
    }
}

fn observer(dir: &Path, argv: &[&str]) -> Observer {
    Observer {
        id: Digest([7; 32]),
        command: Command {
            directory: dir.to_str().unwrap().as_bytes().to_vec(),
            argv: argv.iter().map(|a| a.as_bytes().to_vec()).collect(),
            env: Vec::new(),
        },
        language: Language::Cxx,
        main: FileRef { path: Vec::new(), size: 0, content: Digest([0; 32]) },
        cost_hint: 1,
        origins: vec![Origin { configuration: 0, entry: 0 }],
    }
}

/// Whether the parse refused the command for a reason of `spec/cdb.md`
/// §6.2 rejection 3: what `run_front_end` refuses without running, or with
/// `drv_front_end_unsupported`.
fn refused_by_entry(shard: &Shard) -> bool {
    shard.outcome.status == Status::Rejected
        && (shard.outcome.message == "the command line is not -fsyntax-only"
            || shard.outcome.message == "the command line has not one source input"
            || shard.outcome.message.contains("is not supported by the front-end library entry"))
}

/// `spec/cdb.md` §6.2: a command `KilnCheck` accepts is never refused by
/// the parse for a reason of rejection 3.
fn assert_agrees(command: &Command, shard: &Shard) {
    if KilnCheck.check(command, b"").is_ok() {
        assert!(!refused_by_entry(shard), "KilnCheck accepts {command:?}: {:?}", shard.outcome);
    }
}

fn file_ref(path: &Path) -> FileRef {
    let bytes = std::fs::read(path).unwrap();
    FileRef {
        path: path.to_str().unwrap().as_bytes().to_vec(),
        size: bytes.len() as u64,
        content: content_digest(&bytes),
    }
}

fn refs(paths: &[&Path]) -> Vec<FileRef> {
    let mut v: Vec<FileRef> = paths.iter().map(|p| file_ref(p)).collect();
    v.sort();
    v
}

/// The closure of `parse_observer_with` that returns the unit's errors.
fn errors_of(unit: &Unit<'_>) -> u32 {
    unit.errors()
}

/// The closure of `parse_observer_with` that returns the stack left.
fn stack_of(unit: &Unit<'_>) -> Option<usize> {
    unit.stack_remaining()
}

fn counter(shard: &Shard, name: &str) -> Option<u64> {
    shard.counters.iter().find(|c| c.name == name).map(|c| c.value)
}

// §8.4 outcome and counters: a clean translation unit is `ok`, zero
// errors, header as given; `inputs.bytes`, `inputs.files`, `pp.tokens`.
#[test]
fn s8_4_outcome_clean_unit_is_ok() {
    let f = Fixture::new("clean");
    let main = f.write("main.cpp", "int add(int a, int b) { return a + b; }\n");
    let s = f.parse(".", &["clang++", "-std=c++17", "main.cpp"]);
    assert_eq!(s.observer, Digest([7; 32]));
    assert_eq!(s.phase, Phase::Map);
    assert_eq!(s.round, 3);
    assert_eq!(s.outcome.status, Status::Ok, "{:?}", s.outcome);
    assert_eq!((s.outcome.errors, s.outcome.warnings), (0, 0));
    assert_eq!(s.outcome.message, "");
    assert_eq!(s.inputs, Some(vec![file_ref(&main)]));
    let names: Vec<&str> = s.counters.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["inputs.bytes", "inputs.files", "pp.tokens"], "sorted by name");
    assert_eq!(counter(&s, "inputs.files"), Some(1));
    assert_eq!(counter(&s, "inputs.bytes"), Some(std::fs::metadata(&main).unwrap().len()));
}

// §8.4 outcome: errors are `diagnosed`, counted, the first one's text kept.
#[test]
fn s8_4_outcome_errors_are_diagnosed() {
    let f = Fixture::new("error");
    let main = f.write(
        "main.cpp",
        "int f() { return undeclared_one; }\nint g() { return undeclared_two; }\n",
    );
    let s = f.parse(".", &["c++", "main.cpp"]);
    assert_eq!(s.outcome.status, Status::Diagnosed, "{:?}", s.outcome);
    assert_eq!(s.outcome.errors, 2);
    assert!(s.outcome.message.starts_with("main.cpp:1:"), "{}", s.outcome.message);
    assert!(s.outcome.message.contains("undeclared_one"), "{}", s.outcome.message);
    // A parse happened: the inputs are known.
    assert_eq!(s.inputs, Some(vec![file_ref(&main)]));
}

// §8.4 outcome: warnings are counted, and alone leave the status `ok`.
#[test]
fn s8_4_outcome_warnings_counted() {
    let f = Fixture::new("warnings");
    f.write("main.cpp", "#warning one\n#warning two\nint x;\n");
    let s = f.parse(".", &["c++", "main.cpp"]);
    assert_eq!(s.outcome.status, Status::Ok, "{:?}", s.outcome);
    assert_eq!((s.outcome.errors, s.outcome.warnings), (0, 2));
    // `-Werror` makes them errors.
    let s = f.parse(".", &["c++", "-Werror", "main.cpp"]);
    assert_eq!(s.outcome.status, Status::Diagnosed, "{:?}", s.outcome);
    assert_eq!((s.outcome.errors, s.outcome.warnings), (2, 0));
    assert!(s.outcome.message.contains("one"), "{}", s.outcome.message);
}

// §8.4 inputs: a relative `-I` is found from the command's directory; every
// header once, by real path, sorted, with size and digest.
#[test]
fn s8_4_inputs_relative_include_once_each_sorted() {
    let f = Fixture::new("inputs");
    let a = f.write("proj/include/a.h", "#pragma once\nint a();\n");
    let b =
        f.write("proj/include/sub/b.h", "#ifndef B\n#define B\n#include <a.h>\nint b();\n#endif\n");
    let main = f.write(
        "proj/src/main.cpp",
        "#include <sub/b.h>\n#include <a.h>\n#include <sub/b.h>\n#include \"../include/sub/../a.h\"\nint m() { return a() + b(); }\n",
    );
    let s = f.parse("proj", &["g++", "-Iinclude", "-c", "src/main.cpp"]);
    assert_eq!(s.outcome.status, Status::Ok, "{:?}", s.outcome);
    assert_eq!(s.inputs, Some(refs(&[&a, &b, &main])));
    assert_eq!(counter(&s, "inputs.files"), Some(3));
}

// §8.4 inputs: a header reached through a symbolic link is listed by its
// real path.
#[cfg(unix)]
#[test]
fn s8_4_inputs_symlinked_header_by_real_path() {
    let f = Fixture::new("symlink");
    let real = f.write("real/r.h", "int r();\n");
    std::os::unix::fs::symlink(&real, f.root.join("link.h")).unwrap();
    std::os::unix::fs::symlink(f.root.join("real"), f.root.join("linkdir")).unwrap();
    let main = f.write("main.cpp", "#include \"link.h\"\n#include \"linkdir/r.h\"\nint m();\n");
    let s = f.parse(".", &["c++", "main.cpp"]);
    assert_eq!(s.outcome.status, Status::Ok, "{:?}", s.outcome);
    assert_eq!(s.inputs, Some(refs(&[&real, &main])));
}

// §8 rule 2: deterministic, the same observer and files give the same shard.
#[test]
fn s8_4_deterministic() {
    let f = Fixture::new("determinism");
    f.write("h.h", "#warning w\nstruct S { int x; };\n");
    f.write("main.cpp", "#include \"h.h\"\nint f(S s) { return s.y; }\n");
    let one = f.parse(".", &["c++", "main.cpp"]);
    let two = f.parse(".", &["c++", "main.cpp"]);
    assert_eq!(one.outcome.status, Status::Diagnosed);
    assert_eq!(one, two);
    assert_eq!(one.to_bytes(), two.to_bytes(), "byte for byte once encoded");
}

// §8.4 the run: a C translation unit is parsed as C (`new` is an
// identifier).
#[test]
fn s8_4_run_c_unit() {
    let f = Fixture::new("c");
    let main = f.write("main.c", "int new = 1;\nint use(void) { return new; }\n");
    let s = f.parse(".", &["cc", "-std=c11", "main.c"]);
    assert_eq!(s.outcome.status, Status::Ok, "{:?}", s.outcome);
    assert_eq!(s.inputs, Some(vec![file_ref(&main)]));
    // The same file as C++ does not parse.
    let s = f.parse(".", &["cc", "-x", "c++", "main.c"]);
    assert_eq!(s.outcome.status, Status::Diagnosed);
}

/// Why the records of `main` do not decide a rename (WP-948).
fn wp948_records(name: &str, argv: &[&str], main: &str) -> String {
    use slip_kiln::fresh_name::{Rename, facts};
    let fx = Fixture::new(name);
    fx.write("d.bin", "one");
    fx.write(argv.last().unwrap(), main);
    let mut opts = ParseOptions::default();
    opts.written = true;
    opts.pp_record = true;
    let o = fx.observer(".", argv);
    let (shard, why) = parse_observer_with(&o, Phase::Verify, 1, opts, |unit| {
        let rename = Rename { was: "one", now: "uno", namespace: false, wrote: &|_, _, _| false };
        facts(unit, &rename).records.why
    })
    .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    why.unwrap()
}

#[test]
fn wp948_records_a_unit_of_c() {
    let why = wp948_records("wp948-c", &["cc", "-std=c17", "main.c"], "int x;\n");
    assert_eq!(why, "the unit's language is not C++ below C++26");
}

#[test]
fn wp948_records_a_unit_without_a_preprocessing_record() {
    let fx = Fixture::new("wp948-no-pp");
    fx.write("main.cpp", "int x;\n");
    let o = fx.observer(".", &["c++", "-std=c++20", "main.cpp"]);
    let mut opts = ParseOptions::default();
    opts.written = true;
    let (_, why) = parse_observer_with(&o, Phase::Verify, 1, opts, |unit| {
        let rename = slip_kiln::fresh_name::Rename {
            was: "one",
            now: "uno",
            namespace: false,
            wrote: &|_, _, _| false,
        };
        slip_kiln::fresh_name::facts(unit, &rename).records.why
    })
    .unwrap();
    assert_eq!(why.as_deref(), Some("the front end recorded no preprocessing"));
}

/// The bytes of an `#embed` are data: a name in them is no name, and the
/// front end has no text of the file. The names around it are read.
#[test]
fn wp948_records_an_embedded_file() {
    let main = "const char s[] = {\n#embed \"d.bin\"\n};\n";
    let why = wp948_records("wp948-embed", &["c++", "-std=c++20", "main.cpp"], main);
    assert_eq!(why, "");
    let main = "const char s[] = {\n#embed \"d.bin\" limit(1)\n};\n#ifdef one\n#endif\n";
    let why = wp948_records("wp948-limit", &["c++", "-std=c++20", "main.cpp"], main);
    assert_eq!(why, "a directive names it");
    // One file as text and as data: the text's names are read.
    let main = "const char s[] = {\n#embed \"d.bin\"\n};\n#define one\n#include \"d.bin\"\n";
    let why = wp948_records("wp948-both", &["c++", "-std=c++20", "main.cpp"], main);
    assert_eq!(why, "a macro has the name");
    let main = "const char s[] = {\n#embed \"d.bin\"\n};\nint\n#include \"d.bin\"\n;\n";
    let why = wp948_records("wp948-text", &["c++", "-std=c++20", "main.cpp"], main);
    assert_eq!(why, "");
}

// §8.4 outcome: a command line the driver refuses is `rejected`, with no
// inputs and no counters; so is one the entry refuses, with its message.
#[test]
fn s8_4_outcome_rejected_command() {
    let f = Fixture::new("rejected");
    f.write("main.cpp", "int x;\n");
    let s = f.parse(".", &["clang++", "-fslip-no-such-flag", "main.cpp"]);
    assert_eq!(s.outcome.status, Status::Rejected, "{:?}", s.outcome);
    assert_eq!(s.outcome.errors, 1);
    assert!(s.outcome.message.contains("-fslip-no-such-flag"), "{}", s.outcome.message);
    assert_eq!(s.inputs, None);
    assert!(s.counters.is_empty());

    // `NotSyntaxOnly` and `NotOneInput`: one error, the error's text.
    for (argv, message) in [
        (&["clang++", "-E", "main.cpp"][..], "the command line is not -fsyntax-only"),
        (&["clang++", "-M", "main.cpp"][..], "the command line is not -fsyntax-only"),
        (&["clang++", "main.cpp", "main.cpp"][..], "the command line has not one source input"),
        (&["clang++", "-x", "c++", "-"][..], "the command line has not one source input"),
    ] {
        let s = f.parse(".", argv);
        assert_eq!(s.outcome.status, Status::Rejected, "{argv:?}");
        assert_eq!((s.outcome.errors, s.outcome.warnings), (1, 0), "{argv:?}");
        assert_eq!(s.outcome.message, message, "{argv:?}");
        assert_eq!(s.inputs, None);
        assert!(s.counters.is_empty());
    }
    // `drv_front_end_unsupported`: a driver error.
    let s = f.parse(".", &["clang++", "-verify", "main.cpp"]);
    assert_eq!(s.outcome.status, Status::Rejected, "{:?}", s.outcome);
    assert!(s.outcome.message.contains("'-verify' is not supported"), "{}", s.outcome.message);
    assert_eq!(s.inputs, None);
}

// §8.4 outcome: a command that is not UTF-8 is `rejected` without running
// the front end.
#[test]
fn s8_4_outcome_not_utf8() {
    let f = Fixture::new("utf8");
    f.write("main.cpp", "int x;\n");
    let mut o = f.observer(".", &["clang++", "main.cpp"]);
    o.command.argv.insert(1, b"-DX=\xff".to_vec());
    let s = parse_observer(&o, Phase::Map, 0).unwrap();
    assert_eq!(s.outcome.status, Status::Rejected);
    assert_eq!((s.outcome.errors, s.outcome.warnings), (1, 0));
    assert_eq!(s.outcome.message, "argument `-DX=\u{fffd}` is not UTF-8");
    assert_eq!(s.inputs, None);
}

// §8.4 inputs (WP-025, updated for Kiln WP-5444 withhold contract): a
// missing header is a fatal error (`CutShort`), so Kiln withholds the unit
// (`diagnosed`, `inputs: None`); a non-fatal error leaves the unit `Complete`
// so `inputs` are still recorded.
#[test]
fn s8_4_inputs_missing_header_inputs_known() {
    let f = Fixture::new("missing");
    let _main = f.write("main.cpp", "#include \"nowhere.h\"\nint x;\n");
    let s = f.parse(".", &["c++", "main.cpp"]);
    assert_eq!(s.outcome.status, Status::Diagnosed, "{:?}", s.outcome);
    assert!(s.outcome.message.contains("nowhere.h"), "{}", s.outcome.message);
    assert_eq!(s.inputs, None, "WP-5444 withholds a unit cut short by a fatal missing header");
    assert_eq!(counter(&s, "inputs.files"), None);

    // Non-fatal error: unit completes, so inputs are still known.
    let h = f.write("h.h", "int ok = 1;\n");
    let err_main = f.write("err_main.cpp", "#include \"h.h\"\nint bad = undeclared;\n");
    let s2 = f.parse(".", &["c++", "err_main.cpp"]);
    assert_eq!(s2.outcome.status, Status::Diagnosed, "{:?}", s2.outcome);
    let mut expected = vec![file_ref(&h), file_ref(&err_main)];
    expected.sort_by(|a, b| a.path.cmp(&b.path));
    assert_eq!(s2.inputs, Some(expected));
    assert_eq!(counter(&s2, "inputs.files"), Some(2));
}

// §8.4: `Err` only for a failure of the worker itself.
#[test]
fn s8_4_run_worker_failures_are_err() {
    let f = Fixture::new("failures");
    f.write("main.cpp", "int x;\n");
    let o = observer(&f.root.join("no-such-dir"), &["c++", "main.cpp"]);
    let e = parse_observer(&o, Phase::Map, 0).unwrap_err();
    assert!(e.contains("cannot enter"), "{e}");
}

// §8.4 inputs, with the standard library: system headers are inputs too.
// Checked in `cargo xtask ci` preflight (WP-240); never skips.
#[test]
fn s8_4_inputs_standard_library_headers() {
    let f = Fixture::new("cstddef");
    let main = f.write("main.cpp", "#include <cstddef>\nstd::size_t n = sizeof(int);\n");
    let argv = ["c++", "-std=c++17", "main.cpp"];
    let s = f.parse(".", &argv);
    assert_eq!(s.outcome.status, Status::Ok, "{:?}", s.outcome);
    let inputs = s.inputs.clone().unwrap();
    assert!(inputs.len() > 2, "{inputs:?}");
    assert!(inputs.contains(&file_ref(&main)));
    assert!(inputs.iter().any(|i| i.path.ends_with(b"/cstddef")), "{inputs:?}");
    assert!(inputs.windows(2).all(|w| w[0].path < w[1].path), "sorted, no duplicates");
    for i in &inputs {
        let p = std::str::from_utf8(&i.path).unwrap();
        assert_eq!(std::fs::canonicalize(p).unwrap(), PathBuf::from(p), "real path");
    }
    // And the list is the one `-MD` gave (the parity of §8.4 "Inputs").
    let (_oracle_scratch, old) = f.old(".", &argv);
    assert_eq!(without_tokens(&s), old);
}

// §8.4 the run: Kiln's stack guard is installed on the front end's
// thread, so nesting deeper than its stack ends in Kiln's fatal diagnostic
// (`diagnosed`), not a stack overflow that would abort this test process.
// A small `-fkiln-stack-size=` makes it quick.
#[test]
fn s8_4_run_deep_nesting_is_diagnosed_not_a_crash() {
    let f = Fixture::new("deep");
    let depth = 20_000;
    let text = format!("int x = {}1{};\n", "(".repeat(depth), ")".repeat(depth));
    f.write("main.cpp", &text);
    let s = f.parse(".", &["c++", "-std=c++17", "-fkiln-stack-size=4194304", "main.cpp"]);
    assert_eq!(s.outcome.status, Status::Diagnosed, "{:?}", s.outcome);
    assert!(s.outcome.message.contains("stack"), "{:?}", s.outcome);
}

// §8.4 the run: the entry writes nothing, whatever the command asks for:
// the fixture directory holds the same entries after the parse as before.
#[test]
fn s8_4_run_no_file_created() {
    let f = Fixture::new("nofile");
    f.write("main.cpp", "#include \"h.h\"\nint x;\n");
    f.write("h.h", "int h;\n");
    let before = f.entries();
    for argv in [
        &["clang++", "-MD", "-MF", "x.d", "-o", "x.o", "main.cpp"][..],
        &["clang++", "-Wp,-MMD,elsewhere.d", "-MJ", "frag.json", "main.cpp"][..],
    ] {
        let s = f.parse(".", argv);
        assert_eq!(s.outcome.status, Status::Ok, "{argv:?}: {:?}", s.outcome);
        assert_eq!(f.entries(), before, "{argv:?}");
    }
}

/// `shard` without its counter `pp.tokens`, which the oracle cannot
/// count.
fn without_tokens(shard: &Shard) -> Shard {
    let mut s = shard.clone();
    s.counters.retain(|c| c.name != "pp.tokens");
    s
}

/// A difference of the parity test that §8.4 documents.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Documented {
    /// None: the shards agree but for `pp.tokens`.
    None,
    /// A `diagnosed` unit cut short by `-ferror-limit=` (Kiln WP-5444):
    /// the old `-MD` flow still wrote its dependency rule (`inputs: Some`),
    /// while the library entry withholds the cut-short unit (`inputs: None`).
    WithheldOnErrorLimit,
    /// The first error's message carries the ` [option]` suffix that the
    /// text sink prints and the JSON's `message` does not.
    OptionSuffix,
}

/// §8.4 parity: the shard of `parse_observer` equals the oracle's, field
/// for field, except `pp.tokens` and the documented difference `expect`.
fn assert_parity(f: &Fixture, dir: &str, argv: &[&str], expect: Documented) -> Shard {
    let new = f.parse(dir, argv);
    let (_oracle_scratch, old) = f.old(dir, argv);
    let mut got = without_tokens(&new);
    let mut old = old;
    match expect {
        Documented::None => {}
        Documented::WithheldOnErrorLimit => {
            assert_eq!(new.outcome.status, Status::Diagnosed, "{argv:?}");
            assert_eq!(got.inputs, None, "{argv:?}: WP-5444 withholds the cut-short unit");
            assert!(old.inputs.is_some(), "{argv:?}: the old -MD flow had inputs");
            old.inputs = None;
            old.counters.clear();
        }
        Documented::OptionSuffix => {
            let suffix = got.outcome.message.strip_prefix(&old.outcome.message);
            assert!(
                suffix.is_some_and(|s| s.starts_with(" [") && s.ends_with(']')),
                "{argv:?}: {:?} against {:?}",
                got.outcome.message,
                old.outcome.message
            );
            got.outcome.message.clone_from(&old.outcome.message);
        }
    }
    assert_eq!(got, old, "{argv:?}: the new shard against the old");
    new
}

// §8.4 parity (WP-025 "Tests"): each fixture of the WP against the oracle.
#[test]
fn s8_4_parity_with_the_old_flow() {
    use Documented::{OptionSuffix, WithheldOnErrorLimit};
    let f = Fixture::new("parity");
    let none = Documented::None;

    // Two headers, one guarded, one `#pragma once`, each included twice.
    f.write("guarded.h", "#ifndef G\n#define G\nint g;\n#endif\n");
    f.write("once.h", "#pragma once\nint o;\n");
    f.write(
        "two.cpp",
        "#include \"guarded.h\"\n#include \"once.h\"\n#include \"guarded.h\"\n#include \"once.h\"\n",
    );
    let s = assert_parity(&f, ".", &["c++", "two.cpp"], none);
    assert_eq!(counter(&s, "inputs.files"), Some(3));

    // A header through a symbolic link and through `..`.
    f.write("inc/real.h", "#pragma once\nint r;\n");
    #[cfg(unix)]
    std::os::unix::fs::symlink(f.root.join("inc/real.h"), f.root.join("link.h")).unwrap();
    f.write("sub/links.cpp", "#include \"../link.h\"\n#include \"../sub/../inc/real.h\"\n");
    let s = assert_parity(&f, "sub", &["c++", "links.cpp"], none);
    assert_eq!(counter(&s, "inputs.files"), Some(2));

    // `__has_include` of a file not included and of a missing one.
    f.write("probed.h", "int never;\n");
    f.write(
        "probe.cpp",
        "#if __has_include(\"probed.h\")\n#endif\n#if __has_include(\"absent.h\")\n#endif\nint p;\n",
    );
    let s = assert_parity(&f, ".", &["c++", "probe.cpp"], none);
    assert_eq!(counter(&s, "inputs.files"), Some(2), "probed.h is an input");

    // `#embed` and `__has_embed`.
    f.write_bytes("data.bin", b"\x01\x02\x03");
    f.write_bytes("other.bin", b"\x04");
    f.write(
        "embed.cpp",
        "const unsigned char d[] = {\n#embed \"data.bin\"\n};\nstatic_assert(sizeof d == 3);\n\
         #if __has_embed(\"other.bin\")\n#endif\n#if __has_embed(\"absent.bin\")\n#endif\n",
    );
    let s = assert_parity(&f, ".", &["c++", "-std=c++26", "embed.cpp"], none);
    assert_eq!(s.outcome.status, Status::Ok, "{:?}", s.outcome);
    assert_eq!(counter(&s, "inputs.files"), Some(3));

    // `-include` of a file.
    f.write("pre.h", "int pre;\n");
    f.write("inc.cpp", "int use = pre;\n");
    let s = assert_parity(&f, ".", &["c++", "-include", "pre.h", "inc.cpp"], none);
    assert_eq!(counter(&s, "inputs.files"), Some(2));

    // A header holding invalid UTF-8 and one with a byte-order mark.
    f.write_bytes("bad.h", b"// bad \xFF\xFE bytes\nint bad;\n");
    f.write_bytes("bom.h", b"\xEF\xBB\xBFint bom;\n");
    f.write("bytes.cpp", "#include \"bad.h\"\n#include \"bom.h\"\n");
    let s = assert_parity(&f, ".", &["c++", "bytes.cpp"], none);
    assert_eq!(counter(&s, "inputs.files"), Some(3));

    // Warnings (`-Wall` on an unused variable), and `-Werror`.
    f.write("warn.cpp", "void f() { int unused; }\n");
    let s = assert_parity(&f, ".", &["c++", "-Wall", "warn.cpp"], none);
    assert_eq!((s.outcome.status, s.outcome.warnings), (Status::Ok, 1));
    let s = assert_parity(&f, ".", &["c++", "-Wall", "-Werror", "warn.cpp"], OptionSuffix);
    assert_eq!((s.outcome.status, s.outcome.errors), (Status::Diagnosed, 1));

    // An error in a header: its position in the message.
    f.write("err.h", "int e = undeclared;\n");
    f.write("err.cpp", "#include \"err.h\"\n");
    let s = assert_parity(&f, ".", &["c++", "err.cpp"], none);
    assert!(s.outcome.message.contains("err.h:1:9: "), "{}", s.outcome.message);

    // A fatal missing include: under Kiln WP-5444 (withhold contract), the
    // cut-short unit has no inputs, matching the old `-MD` flow.
    f.write("fatal.cpp", "int before;\n#include \"nowhere.h\"\nint after;\n");
    let s = assert_parity(&f, ".", &["c++", "fatal.cpp"], none);
    assert_eq!(s.outcome.errors, 1);

    // `-ferror-limit=1` with three errors: WP-5444 withholds the cut-short unit.
    f.write("limit.cpp", "int a = x1;\nint b = x2;\nint c = x3;\n");
    let s = assert_parity(&f, ".", &["c++", "-ferror-limit=1", "limit.cpp"], WithheldOnErrorLimit);
    assert_eq!(s.outcome.status, Status::Diagnosed);

    // An unknown `-std=`: rejected.
    let s = assert_parity(&f, ".", &["c++", "-std=c++99x", "two.cpp"], none);
    assert_eq!(s.outcome.status, Status::Rejected);

    // A missing main file: rejected, two driver errors as `kiln` prints.
    let s = assert_parity(&f, ".", &["c++", "missing.cpp"], none);
    assert_eq!((s.outcome.status, s.outcome.errors), (Status::Rejected, 2));
}

// §8.4 counters: `pp.tokens` is the tokens the parser received, the end of
// file not counted, and the same on a second run.
#[test]
fn s8_4_counters_pp_tokens_by_hand() {
    let f = Fixture::new("tokens");
    f.write("h.h", "#define TWO 2\nint h_decl;\n");
    f.write("main.cpp", "#include \"h.h\"\nint main_v = TWO + 1;\n");
    let s = f.parse(".", &["c++", "main.cpp"]);
    assert_eq!(s.outcome.status, Status::Ok, "{:?}", s.outcome);
    // By hand: `int h_decl ;` (3), `int main_v = 2 + 1 ;` (7).
    assert_eq!(counter(&s, "pp.tokens"), Some(10));
    let again = f.parse(".", &["c++", "main.cpp"]);
    assert_eq!(counter(&again, "pp.tokens"), Some(10));
    // No parse: no counter at all.
    let s = f.parse(".", &["c++", "-std=c++99x", "main.cpp"]);
    assert!(s.counters.is_empty());
}

// §8.4 `parse_observer_with`: the closure sees the finished unit.
#[test]
fn s8_4_with_closure_sees_the_unit() {
    let f = Fixture::new("with");
    let header = f.write("h.h", "int helper(int);\n");
    let main = f.write("main.cpp", "#include \"h.h\"\nint wanted(int x) { return helper(x); }\n");
    let o = f.observer(".", &["c++", "main.cpp"]);
    let (shard, seen) = parse_observer_with(&o, Phase::Map, 3, ParseOptions::default(), |unit| {
        let ast = unit.ast();
        let found = ast.decls.ids().any(|d| {
            let node = ast.decls.get(d);
            node.kind() == DeclKind::Function
                && node.name().as_ident().is_some_and(|s| s.as_str(ast.symbols()) == "wanted")
        });
        let sm = unit.sm();
        let main_path = unit.main_file().and_then(|m| unit.real_path(m)).map(<[u8]>::to_vec);
        let header_path = sm
            .file_ids()
            .find(|&b| sm.file_name(b).ends_with("h.h"))
            .and_then(|b| unit.real_path(b))
            .map(<[u8]>::to_vec);
        let virtual_buffers: Vec<_> =
            sm.file_ids().filter(|&b| sm.file_origin(b) == FileOrigin::Virtual).collect();
        let virtual_paths =
            virtual_buffers.iter().filter(|&&b| unit.real_path(b).is_some()).count();
        (found, main_path, header_path, virtual_buffers.len(), virtual_paths, unit.errors())
    })
    .unwrap();
    let (found, main_path, header_path, virtuals, virtual_paths, errors) = seen.unwrap();
    assert!(found, "the closure finds `wanted` in the AST");
    let inputs = shard.inputs.unwrap();
    let entry = |p: &Path| inputs.iter().find(|i| i.path == file_ref(p).path).unwrap().path.clone();
    assert_eq!(main_path, Some(entry(&main)));
    assert_eq!(header_path, Some(entry(&header)));
    assert!(virtuals >= 1, "the predefines are a buffer");
    assert_eq!(virtual_paths, 0, "the predefines have no real path");
    assert_eq!(errors, 0);
}

// §8.4 `Unit::token_end`: Kiln's end of a token with the unit's own
// interner and lexer options. In C++03 `u8"x"` is the identifier `u8` and
// a string (one token in C++11 and later, and in Kiln's default options);
// a token spliced over a line ends after the splice.
#[test]
fn s8_4_with_token_end_uses_the_unit_lexer_options() {
    let f = Fixture::new("token-end");
    f.write("main.cpp", "const char *s = u8\"x\";\nint ab\\\ncd;\n");
    let o = f.observer(".", &["c++", "-std=c++03", "main.cpp"]);
    let (_, seen) = parse_observer_with(&o, Phase::Map, 3, ParseOptions::default(), |unit| {
        let sm = unit.sm();
        let main = unit.main_file().expect("a main file");
        let text = sm.text(main);
        let at = |needle: &str| {
            let k = text.find(needle).expect("in the text");
            sm.loc(main, u32::try_from(k).unwrap())
        };
        let len = |needle: &str| {
            let lo = at(needle);
            unit.token_end(lo).and_then(|e| sm.same_entry_distance(lo, e))
        };
        (len("u8"), len("ab"), unit.token_end(at(" =")))
    })
    .unwrap();
    assert_eq!(seen, Some((Some(2), Some(6), None)), "`u8`; `ab\\\ncd`; a blank is no token");
}

// `spec/api.md` §1 unit order through a real `-include` (WP-084): Kiln
// writes the forced include as an `#include` line in `<built-in>`, a root
// it creates after the main file and reads before it. The predefines and
// every location of a forced header (and of a header it includes) come
// before every location of the main file. The tree is under the target
// directory.
#[test]
fn s1_unit_order_forced_include_comes_before_the_main_file() {
    use slip_kiln::kiln::ast::ids::ExprId;
    use slip_kiln::kiln::source::Loc;
    use slip_kiln::ranges::unit_order;
    use std::cmp::Ordering;
    let dir = case_scratch::Scratch::from_root(common::work_root, "slip-kiln-wp084-forced-include")
        .unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let dir = std::fs::canonicalize(&dir).unwrap();
    std::fs::write(dir.join("pre.h"), "int p1 = 11;\n#include \"pre2.h\"\nint p2 = 12;\n").unwrap();
    std::fs::write(dir.join("pre2.h"), "int q1 = 21;\n").unwrap();
    std::fs::write(dir.join("main.cpp"), "#define E 31\nint m0 = 30;\nint m1 = E;\n").unwrap();
    let o = observer(&dir, &["c++", "-include", "pre.h", "main.cpp"]);
    let (shard, seen) = parse_observer_with(&o, Phase::Map, 3, ParseOptions::default(), |unit| {
        let sm = unit.sm();
        let ast = unit.ast();
        let main = unit.main_file().expect("a main file");
        let named = |n: &str| sm.file_ids().find(|&f| sm.file_name(f).ends_with(n)).expect(n);
        let (builtin, pre, pre2) = (named("<built-in>"), named("/pre.h"), named("/pre2.h"));
        assert!(builtin.index() > main.index(), "Kiln creates <built-in> after the main file");
        // The first token of every expression (the integer literals), by
        // the file it is in; a forced header's tokens are in the range of
        // its inclusion, not in the buffer's own range.
        let firsts: Vec<_> = (1..=ast.exprs.len())
            .filter_map(|k| ExprId::try_new(u32::try_from(k).ok()?))
            .map(|e| ast.begin_loc(e))
            .filter(|l| l.is_valid())
            .collect();
        let in_file = |f| -> Vec<_> {
            firsts
                .iter()
                .copied()
                .filter(|&l| sm.offset_of(l).is_some_and(|(g, _)| g == f))
                .collect()
        };
        let (forced, nested, mut written) = (in_file(pre), in_file(pre2), in_file(main));
        written.extend(firsts.iter().copied().filter(|l| l.is_macro()));
        // Every byte of each inclusion range of a forced header, every
        // byte of <built-in> (the `#include` line), and those tokens;
        // against every byte of the main file and its tokens, `E`'s
        // expansion included.
        let range_of = |l: Loc| {
            let (f, off) = sm.offset_of(l).unwrap();
            let base = l.to_raw() - off;
            let len = u32::try_from(sm.text(f).len()).unwrap();
            (0..=len).map(move |o| Loc::from_raw(base + o))
        };
        let bytes = |f| {
            let len = u32::try_from(sm.text(f).len()).unwrap();
            (0..=len).map(move |o| sm.loc(f, o))
        };
        let mut before: Vec<_> = bytes(builtin).collect();
        before.extend(range_of(forced[0]).chain(range_of(nested[0])));
        before.push(sm.include_loc(forced[0]));
        let after: Vec<_> = bytes(main).chain(written.iter().copied()).collect();
        let mut wrong = 0;
        for &a in &before {
            for &b in &after {
                wrong += usize::from(unit_order(sm, a, b) != Ordering::Less);
                wrong += usize::from(unit_order(sm, b, a) != Ordering::Greater);
            }
        }
        // Translation order: 11, 21, 12, 30, 31.
        let order = [forced[0], nested[0], forced[1], written[0], written[1]];
        assert!(written[1].is_macro(), "31 comes from `E`");
        for w in order.windows(2) {
            wrong += usize::from(unit_order(sm, w[0], w[1]) != Ordering::Less);
        }
        (wrong, (forced.len(), nested.len(), written.len()), unit.errors())
    })
    .unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
    assert_eq!(shard.outcome.status, Status::Ok);
    let (wrong, counts, errors) = seen.unwrap();
    assert_eq!((counts, errors), ((2, 1, 2), 0));
    assert_eq!(wrong, 0, "every forced location before every main location");
}

/// The literals `#embed` gives in a C23 unit, as `(locations of the
/// embedded literals, the location of the `9` after them)`, and what
/// `f` answers for them.
fn with_embed<R: Send>(
    f: impl FnOnce(&Unit<'_>, &[slip_kiln::kiln::source::Loc], slip_kiln::kiln::source::Loc) -> R + Send,
) -> R {
    use slip_kiln::kiln::ast::ids::ExprId;
    use slip_kiln::kiln::source::Span;
    let fx = Fixture::new("embed");
    fx.write_bytes("d.bin", &[2, 3]);
    fx.write("main.c", "const unsigned char d[] = {\n#embed \"d.bin\"\n, 9 };\n");
    let o = fx.observer(".", &["cc", "-std=c23", "main.c"]);
    // The record: `slip_kiln::ranges` answers from it (WP-369).
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    let (shard, seen) = parse_observer_with(&o, Phase::Map, 3, opts, |unit| {
        let (sm, ast) = (unit.sm(), unit.ast());
        let firsts: Vec<_> = (1..=ast.exprs.len())
            .filter_map(|k| ExprId::try_new(u32::try_from(k).ok()?))
            .map(|e| ast.begin_loc(e))
            .filter(|l| l.is_valid())
            .collect();
        // Kiln WP-2544: the bytes are an expansion entry of kind `Embed`.
        let mut embedded: Vec<_> = firsts
            .iter()
            .copied()
            .filter(|&l| {
                sm.expansion_info(l)
                    .is_some_and(|e| e.kind == slip_kiln::kiln::source::ExpansionKind::Embed)
            })
            .collect();
        // A literal and its implicit conversion begin at one location.
        embedded.sort();
        embedded.dedup();
        let nine = firsts
            .iter()
            .copied()
            .find(|&l| unit.token_end(l).and_then(|e| sm.span_text(Span::new(l, e))) == Some("9"))
            .expect("the 9");
        f(unit, &embedded, nine)
    })
    .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    seen.expect("the closure ran")
}

// `spec/landed/api/WP-084.md`: the tokens of `#embed` are spelled in a
// `<scratch space>` buffer. Since Kiln WP-2544 they are locations of an
// expansion entry of kind `Embed` whose expansion is the directive's `#`,
// so unit order ranks them where the directive is: before the `9` that
// follows (they ranked after the main file before). They get no range.
#[test]
fn s1_embed_tokens_have_no_range_and_rank_where_the_directive_is() {
    use slip_kiln::ranges::{file_range, unit_order};
    use std::cmp::Ordering;
    let (n, ranges, before_nine) = with_embed(|unit, embedded, nine| {
        let sm = unit.sm();
        let ranges = embedded.iter().filter(|&&l| file_range(unit, l, l).is_some()).count();
        let before_nine =
            embedded.iter().filter(|&&l| unit_order(sm, l, nine) == Ordering::Less).count();
        (embedded.len(), ranges, before_nine)
    });
    assert_eq!(n, 2, "two embedded literals");
    assert_eq!(ranges, 0, "no range for an embedded literal");
    assert_eq!(before_nine, 2, "before what follows the directive");
}

// An edit inside `#embed`'s bytes, or across them, has no range
// (`spec/edits.md` §2.3): one embedded literal is in no file the unit
// entered, and a span from the `{` before the directive to the `9` after
// it holds the directive line.
#[test]
fn s1_an_edit_inside_or_across_embed_bytes_has_no_range() {
    use slip_kiln::kiln::source::Span;
    use slip_kiln::ranges::{NoRange, file_range_or_why_in};
    let (inside, across) = with_embed(|unit, embedded, nine| {
        let sm = unit.sm();
        let tokens = unit.tokens();
        let main = unit.main_file().expect("a main file");
        let open = u32::try_from(sm.text(main).find('{').expect("the brace")).unwrap();
        let inside: Vec<_> = embedded
            .iter()
            .map(|&l| {
                file_range_or_why_in(&tokens, Span::new(l, unit.token_end(l).expect("an end")))
            })
            .collect();
        let end = unit.token_end(nine).expect("the end of the 9");
        let across = [
            file_range_or_why_in(&tokens, Span::new(sm.loc(main, open), end)),
            file_range_or_why_in(&tokens, Span::new(embedded[0], end)),
        ];
        (inside, across)
    });
    println!("inside {inside:?}, across {across:?}");
    assert!(
        inside.iter().all(|r| matches!(r, Err(NoRange::Scratch | NoRange::Kiln))),
        "{inside:?}"
    );
    assert!(
        across.iter().all(|r| matches!(r, Err(NoRange::Directive | NoRange::Kiln))),
        "{across:?}"
    );
}

// §8.4 `parse_observer_with`: the closure runs for a `diagnosed` unit and
// not for a `rejected` one.
#[test]
fn s8_4_with_closure_runs_when_a_parse_happened() {
    let f = Fixture::new("with-status");
    f.write("bad.cpp", "int x = nope;\n");
    let o = f.observer(".", &["c++", "bad.cpp"]);
    let (shard, seen) =
        parse_observer_with(&o, Phase::Map, 3, ParseOptions::default(), errors_of).unwrap();
    assert_eq!(shard.outcome.status, Status::Diagnosed);
    assert_eq!(seen, Some(1));
    for argv in [&["c++", "-std=c++99x", "bad.cpp"][..], &["c++", "-E", "bad.cpp"][..]] {
        let o = f.observer(".", argv);
        let (shard, seen) =
            parse_observer_with(&o, Phase::Map, 3, ParseOptions::default(), |_| -> u8 {
                panic!("not called")
            })
            .unwrap();
        assert_eq!(shard.outcome.status, Status::Rejected, "{argv:?}");
        assert_eq!(seen, None, "{argv:?}");
    }
}

// §8.4 the run: a closure that panics is `Err`, and the next call works.
#[test]
fn s8_4_with_panicking_closure_is_err() {
    let f = Fixture::new("with-panic");
    f.write("main.cpp", "int x;\n");
    let o = f.observer(".", &["c++", "main.cpp"]);
    let e = parse_observer_with(&o, Phase::Map, 3, ParseOptions::default(), |_| -> u8 {
        panic!("boom {}", 7)
    })
    .unwrap_err();
    assert_eq!(e, "the front end panicked: boom 7");
    let (shard, seen) =
        parse_observer_with(&o, Phase::Map, 3, ParseOptions::default(), errors_of).unwrap();
    assert_eq!((shard.outcome.status, seen), (Status::Ok, Some(0)));
}

// §8.4 inputs: an `#embed` resource that cannot be read here is `Err`
// (`read_consulted`'s unit test in `src/parse.rs`). Kiln's header search
// reads a resource whole when it finds it, so a directory or an unreadable
// file is never found: not consulted, not an input, no `Err`
// (`spec/landed/model/WP-025.md`).
#[test]
fn s8_4_inputs_directory_embed_resource_is_not_found() {
    let f = Fixture::new("embed-dir");
    std::fs::create_dir_all(f.root.join("res.bin")).unwrap();
    let main = f.write("main.cpp", "#if __has_embed(\"res.bin\")\n#error found\n#endif\nint x;\n");
    let s = f.parse(".", &["c++", "-std=c++26", "main.cpp"]);
    assert_eq!(s.outcome.status, Status::Ok, "{:?}", s.outcome);
    assert_eq!(s.inputs, Some(vec![file_ref(&main)]));
}

// §8.4 `stack_remaining`: inside the closure the calling thread is the
// front end's, under Kiln's stack guard, with most of Kiln's 1 GiB left;
// `-fkiln-stack-size=` sets it. Outside, no guard: `None`.
#[test]
fn s8_4_with_closure_stack_remaining() {
    let f = Fixture::new("stack");
    f.write("main.cpp", "int x;\n");
    let left = |argv: &[&str]| {
        let o = f.observer(".", argv);
        let (shard, seen) =
            parse_observer_with(&o, Phase::Map, 3, ParseOptions::default(), stack_of).unwrap();
        assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
        seen.unwrap().expect("a guard on the front end's thread")
    };
    let default = left(&["c++", "main.cpp"]);
    assert!(default > 1000 << 20 && default <= 1 << 30, "{default}");
    let small = left(&["c++", "-fkiln-stack-size=32M", "main.cpp"]);
    assert!(small > 16 << 20 && small <= 32 << 20, "{small}");
}

/// The child of [`s8_4_run_reproducible_time`]: set in its environment.
const TIME_CHILD: &str = "SLIP_KILN_TIME_CHILD";

/// A unit that is `ok` exactly when `__DATE__`, `__TIME__` and
/// `__TIMESTAMP__` are those of the Unix epoch.
const EPOCH_CHECK: &str = "\
constexpr bool same(const char *a, const char *b) {
  while (*a && *a == *b) { ++a; ++b; }
  return *a == *b;
}
static_assert(same(__DATE__, \"Jan  1 1970\"), \"date\");
static_assert(same(__TIME__, \"00:00:00\"), \"time\");
static_assert(same(__TIMESTAMP__, \"Thu Jan  1 00:00:00 1970\"), \"timestamp\");
";

// §8.4 the run: `-fkiln-reproducible-time` fixes `__DATE__`, `__TIME__`
// and `__TIMESTAMP__` at the epoch whatever `SOURCE_DATE_EPOCH` (and
// Kiln's `KILN_REPRODUCIBLE_TIME`) hold. The front end reads the
// process's environment, which the tests of this binary share, so the
// parse runs in a child: this binary again, with both set to 14 November
// 2023 and only this test selected.
#[test]
fn s8_4_run_reproducible_time() {
    if std::env::var_os(TIME_CHILD).is_some() {
        assert_eq!(std::env::var("SOURCE_DATE_EPOCH").as_deref(), Ok("1700000000"));
        let f = Fixture::new("time");
        f.write("main.cpp", EPOCH_CHECK);
        let s = f.parse(".", &["c++", "-std=c++17", "main.cpp"]);
        assert_eq!(s.outcome.status, Status::Ok, "{:?}", s.outcome);
        // The check itself fails on another date.
        f.write("other.cpp", &EPOCH_CHECK.replace("1970", "2023"));
        let s = f.parse(".", &["c++", "-std=c++17", "other.cpp"]);
        assert_eq!(s.outcome.status, Status::Diagnosed, "{:?}", s.outcome);
        return;
    }
    let out = proc::program(std::env::current_exe().unwrap())
        .args(["s8_4_run_reproducible_time", "--exact", "--test-threads=1", "--nocapture"])
        .env(TIME_CHILD, "1")
        .env("SOURCE_DATE_EPOCH", "1700000000")
        .env("KILN_REPRODUCIBLE_TIME", "1700000000")
        .output()
        .unwrap();
    let stdout = String::from_utf8_lossy(&out.stdout);
    assert!(
        out.status.success() && stdout.contains("1 passed"),
        "the child failed:\n{stdout}\n{}",
        String::from_utf8_lossy(&out.stderr)
    );
}

const SWITCH_CHILD: &str = "SLIP_KILN_SWITCH_CHILD";

// WP-163 fix round 1 (F3): Kiln reads `KILN_VERIFY_SUBST_FAILED` and
// `KILN_FN_NAMES_VERIFY` from the process environment on every parse
// since the pin `60fb5ab9d`, and Slip cannot set the checks they turn on
// off (`slip_kiln::check::kiln_switch_in_environment`): while one is set
// the unit is `rejected`, naming it. In a child, as `s8_4_run_reproducible_time`:
// this binary again with one variable set and only this test selected.
// Set to what Kiln reads as off, the parse runs.
#[test]
fn wp163_kiln_switch_in_environment_is_refused() {
    if let Some(var) = std::env::var_os(SWITCH_CHILD) {
        let var = var.to_str().unwrap().to_owned();
        let f = Fixture::new("switch");
        f.write("main.cpp", "int x;\n");
        let s = f.parse(".", &["c++", "-std=c++17", "main.cpp"]);
        let off = std::env::var_os(&var).is_some_and(|v| v == "0" || v.is_empty());
        if off {
            assert_eq!(s.outcome.status, Status::Ok, "{:?}", s.outcome);
        } else {
            assert_eq!(s.outcome.status, Status::Rejected, "{:?}", s.outcome);
            assert!(s.outcome.message.contains(&var), "{:?}", s.outcome);
        }
        return;
    }
    for (var, value) in [
        ("KILN_VERIFY_SUBST_FAILED", "1"),
        ("KILN_VERIFY_SUBST_FAILED", "yes"),
        ("KILN_VERIFY_SUBST_FAILED", "0"),
        ("KILN_FN_NAMES_VERIFY", "1"),
        ("KILN_FN_NAMES_VERIFY", "0"),
    ] {
        let out = proc::program(std::env::current_exe().unwrap())
            .args(["wp163_kiln_switch_in_environment_is_refused", "--exact", "--test-threads=1"])
            .arg("--nocapture")
            .env(SWITCH_CHILD, var)
            .env(var, value)
            .output()
            .unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && stdout.contains("1 passed"),
            "{var}={value}: the child failed:\n{stdout}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

// `KILN_VERIFY_WRITTEN_REFS=1` turns on Kiln's written-reference verifier
// (`kiln_driver/src/env.rs:91-93`, `syntax_cmd.rs:381`, `:405`); any other
// value (`"0"`, `""`, `"yes"`, `"2"`) or unset is read as off.
#[test]
fn kiln_verify_written_refs_in_environment_is_refused() {
    const CHILD: &str = "SLIP_KILN_WRITTEN_REFS_SWITCH_CHILD";
    if let Some(expect) = std::env::var_os(CHILD) {
        let f = Fixture::new("written-refs-switch");
        f.write("main.cpp", "int x;\n");
        let s = f.parse(".", &["c++", "-std=c++17", "main.cpp"]);
        if expect == "refuse" {
            assert_eq!(s.outcome.status, Status::Rejected, "{:?}", s.outcome);
            assert!(s.outcome.message.contains("KILN_VERIFY_WRITTEN_REFS"), "{:?}", s.outcome);
        } else {
            assert_eq!(s.outcome.status, Status::Ok, "{:?}", s.outcome);
        }
        return;
    }
    for (value, expect) in [
        (Some("1"), "refuse"),
        (Some("0"), "ok"),
        (Some(""), "ok"),
        (Some("yes"), "ok"),
        (Some("2"), "ok"),
        (None, "ok"),
    ] {
        let mut cmd = proc::program(std::env::current_exe().unwrap());
        cmd.args([
            "kiln_verify_written_refs_in_environment_is_refused",
            "--exact",
            "--test-threads=1",
            "--nocapture",
        ])
        .env(CHILD, expect)
        .env_remove("KILN_VERIFY_SUBST_FAILED")
        .env_remove("KILN_FN_NAMES_VERIFY")
        .env_remove("KILN_VERIFY_WRITTEN_REFS");
        if let Some(v) = value {
            cmd.env("KILN_VERIFY_WRITTEN_REFS", v);
        }
        let out = cmd.output().unwrap();
        let stdout = String::from_utf8_lossy(&out.stdout);
        assert!(
            out.status.success() && stdout.contains("1 passed"),
            "KILN_VERIFY_WRITTEN_REFS={value:?} ({expect}): the child failed:\n{stdout}\n{}",
            String::from_utf8_lossy(&out.stderr)
        );
    }
}

// §8.4 outcome, at the Kiln pin `83566cc47` (WP-044): the smallest
// reproducers of the Oven panics Slip reported (docs/requests/KD1, KD2),
// which failed at the old pin `62d190007`, parse `ok`.
#[test]
fn s8_4_outcome_kd1_kd2_reproducers_are_ok() {
    let f = Fixture::new("kd");
    let cases = [
        // KD1 §1: an assignment of an array new with a bound that is not
        // a constant, of a class with a default member initialiser.
        (
            "kd1_new.cpp",
            "struct S { unsigned x = 0; };\nS *p;\n\
             void f(unsigned long n) { p = new S[n]; }\n",
        ),
        // KD1 §2: a bit-field of an anonymous union through `->`, in an
        // instantiated body.
        (
            "kd1_union.cpp",
            "struct T { union { unsigned a : 2; int other; }; };\n\
             template <class P> void ensure(T *t, T *ct) { t->a = ct->a; }\n\
             void g(T *t) { ensure<int>(t, t); }\n",
        ),
        // KD2: a parenthesised `std::min` call as a shift count.
        (
            "kd2_minmax.cpp",
            "namespace std {\n\
             template <class T> constexpr const T &min(const T &a, const T &b) \
             { return b < a ? b : a; }\n}\n\
             unsigned long long f(unsigned long n) \
             { return 1ull << (std::min((unsigned long)31, n)); }\n",
        ),
    ];
    for (name, text) in cases {
        f.write(name, text);
        let s = f.parse(".", &["clang++", "-std=c++17", name]);
        assert_eq!(s.outcome.status, Status::Ok, "{name}: {:?}", s.outcome);
        assert_eq!((s.outcome.errors, s.outcome.warnings), (0, 0), "{name}");
    }
}

// §8.4 the run (WP-044): the entry leaves Kiln's written-reference and
// declaration-extent tables off (`spec/ast.md` §18, §19, so at Kiln
// `83566cc47` and still at `4a83f6e3c`), so a unit full of uses has both empty.
#[test]
fn s8_4_run_written_refs_and_decl_extents_are_off() {
    let f = Fixture::new("written-refs-off");
    f.write(
        "main.cpp",
        "namespace n { struct A { int v; }; int g(A); }\n\
         int use(n::A a) { return n::g(a) + a.v; }\n",
    );
    let o = f.observer(".", &["c++", "main.cpp"]);
    let (shard, seen) = parse_observer_with(&o, Phase::Map, 3, ParseOptions::default(), |unit| {
        let ast = unit.ast();
        (
            ast.written_refs.is_on(),
            ast.written_refs.len(),
            ast.decl_extents.is_on(),
            ast.decl_extents.len(),
        )
    })
    .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    assert_eq!(seen, Some((false, 0, false, 0)));
}

/// A source with one object-like and one function-like macro, and a
/// string literal with a suffix (`docs/wp/WP-101.md`, "Tests").
const MACROS: &str = "#define ONE 1\n#define F(x) (x)\n\
                      unsigned long long operator\"\"_x(const char *, decltype(sizeof 0));\n\
                      int bar = ONE;\nint b = F(bar) + 2;\nauto s = \"ab\"_x;\n";

/// The offset in `MACROS` of the first `needle`.
fn at(needle: &str) -> u32 {
    u32::try_from(MACROS.find(needle).unwrap()).unwrap()
}

// §8.4 the run (WP-101): with `ParseOptions::pp_record` the closure reads
// Kiln's preprocessing record, which has each expansion of the main file
// naming its macro; without it there is no record.
#[test]
fn s8_4_run_pp_record_on_request() {
    let f = Fixture::new("pp-record");
    f.write("main.cpp", MACROS);
    let o = f.observer(".", &["c++", "-std=c++17", "main.cpp"]);
    let mut on = ParseOptions::default();
    on.pp_record = true;
    let (shard, seen) = parse_observer_with(&o, Phase::Map, 3, on, |unit| {
        let (sm, ast) = (unit.sm(), unit.ast());
        let main = unit.main_file().unwrap();
        let rec = unit.pp_record()?;
        let names: Vec<(String, String)> = rec
            .exps()
            .iter()
            .filter(|e| sm.offset_of(e.name).is_some_and(|(file, _)| file == main))
            .map(|e| {
                let by_def = rec.def(e.def).def.name().as_str(ast.symbols()).to_owned();
                let (_, lo) = sm.offset_of(e.name).unwrap();
                let written = sm.text(main)[lo as usize..].split(['(', ';']).next().unwrap();
                (by_def, written.trim().to_owned())
            })
            .collect();
        Some(names)
    })
    .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    let both = |n: &str| (n.to_owned(), n.to_owned());
    assert_eq!(seen, Some(Some(vec![both("ONE"), both("F")])));

    let (off, seen) = parse_observer_with(&o, Phase::Map, 3, ParseOptions::default(), |unit| {
        unit.pp_record().is_none()
    })
    .unwrap();
    assert_eq!(seen, Some(true), "the record is off by default");
    assert_eq!(off, shard, "the shard does not depend on the record");
}

// WP-101 decision 1: Kiln's editable ranges (`SourceManager::
// editable_file_range`) and `kiln::lex::token_end`, reached through
// `slip_kiln` and read as Kiln means them. The expected answers are those
// of Kiln's `kiln_pp/tests/editable_range.rs` (`file_tokens_and_bad_ranges`,
// `cpp_replace_whole_expansions_only`, `cpp_subst_argument_ranges`) and
// `kiln_lex/tests/token_end.rs`.
#[test]
fn s8_4_run_editable_ranges_and_token_end_through_slip_kiln() {
    use slip_kiln::kiln::lex::{Interner, LexOptions, Std, token_end};
    use slip_kiln::kiln::source::{ExpansionKind, Span};

    let f = Fixture::new("editable");
    f.write("main.cpp", MACROS);
    let o = f.observer(".", &["c++", "-std=c++17", "main.cpp"]);
    let (shard, seen) = parse_observer_with(&o, Phase::Map, 3, ParseOptions::default(), |unit| {
        let sm = unit.sm();
        let main = unit.main_file().unwrap();
        let text = |r: Option<(_, u32, u32)>| {
            r.map(|(file, lo, hi)| {
                assert_eq!(file, main);
                sm.text(main)[lo as usize..hi as usize].to_owned()
            })
        };
        // A range wholly in the file is that range.
        let file_range = Span::new(sm.loc(main, at("int bar")), sm.loc(main, at(" = ONE")));
        let whole = (sm.editable_range(file_range) == Some(file_range))
            .then(|| text(sm.editable_file_range(file_range)));
        // `bar` as `F`'s argument: the macro-argument entry spelled where
        // the argument is written.
        let written = sm.loc(main, at("bar) + 2"));
        let arg = sm
            .expansion_entries(0)
            .find(|e| e.info.kind == ExpansionKind::MacroArg && e.info.spelling == written)
            .expect("the argument's entry")
            .info
            .base;
        // Begins inside `F`'s expansion (after its `(`), ends outside it.
        let across = Span::new(arg, sm.loc(main, at(";\nauto")));
        // The argument's tokens: its bytes in the file.
        let in_arg = Span::new(arg, arg.with_offset(3));
        let lex = LexOptions::new(Std::Cxx17);
        let interner = Interner::new();
        let end = |needle: &str| {
            let lo = sm.loc(main, at(needle));
            token_end(sm, &interner, lo, lex).and_then(|e| sm.same_entry_distance(lo, e))
        };
        (
            whole,
            text(sm.editable_file_range(across)),
            text(sm.editable_file_range(in_arg)),
            end("bar = ONE"),
            end("\"ab\"_x"),
        )
    })
    .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    let (whole, across, in_arg, ident, literal) = seen.unwrap();
    assert_eq!(whole, Some(Some("int bar".to_owned())));
    assert_eq!(across, None, "a range from inside an expansion to outside it");
    assert_eq!(in_arg, Some("bar".to_owned()));
    assert_eq!(ident, Some(3), "an identifier");
    assert_eq!(literal, Some(6), "a string literal with its suffix");
}

// WP-173 item 5 (Kiln WP-3685, commit `42bee5e1b`, merged at `040bc36bf`,
// Kiln PR #947): inheriting constructors from `std::pair<K, V>` in a
// `DenseMapPair`-like class whose value type is a nested class with default
// member initializers must parse with no error diagnostic at both C++17 and
// C++20. Adapted from Kiln's regression tests
// `kiln/tests/conformance/namespace.udecl/inherited-ctor-std-pair-nested-nsdmi-cxx17-run.cpp`
// and `inherited-ctor-std-pair-nested-nsdmi-cxx20-run.cpp` (which failed at
// the old pin `60fb5ab9d`, regression since `1f2951a7b`).
#[test]
fn wp173_inherited_ctor_std_pair_nested_nsdmi_parses_cleanly() {
    let f = Fixture::new("wp3685");
    f.write(
        "main.cpp",
        "#include <utility>\n\
         template <class K, class V> struct DP : std::pair<K, V> { using std::pair<K, V>::pair; };\n\
         template <class K, class V> struct Map { char s[sizeof(DP<K, V>)]; };\n\
         struct M {\n\
           struct Data { bool H = false; unsigned ID = 0; };\n\
           Map<const int *, Data> Info;\n\
         };\n\
         int main() {\n\
           M m;\n\
           M::Data d;\n\
           return (d.H || d.ID != 0) ? 1 : 0;\n\
         }\n",
    );
    for std in ["-std=c++17", "-std=c++20"] {
        let s = f.parse(".", &["clang++", std, "main.cpp"]);
        assert_eq!(s.outcome.status, Status::Ok, "{std}: {:?}", s.outcome);
        assert_eq!((s.outcome.errors, s.outcome.warnings), (0, 0), "{std}: {:?}", s.outcome);
    }
}

// WP-173 (Kiln WP-3650, `332560efa`): `FrontEndOptions::static_init_facts`
// stays off by default everywhere in Slip, so `Ast::static_init_facts` is
// false and `Ast::static_init_fact` is `None` for every static variable.
#[test]
fn wp173_static_init_facts_is_off() {
    let f = Fixture::new("static-init-off");
    f.write("main.cpp", "static int g = 42;\nint f() { static int s = g; return s; }\n");
    let o = f.observer(".", &["c++", "-std=c++20", "main.cpp"]);
    let (shard, seen) = parse_observer_with(&o, Phase::Map, 3, ParseOptions::default(), |unit| {
        let ast = unit.ast();
        let any_fact = (1..=ast.decls.len() as u32)
            .map(slip_kiln::kiln::ast::DeclId::new)
            .any(|d| ast.static_init_fact(d).is_some());
        (ast.static_init_facts, any_fact)
    })
    .unwrap();
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    assert_eq!(seen, Some((false, false)));
}

// WP-148 item 1 (Kiln WP-2121): two parses with different working
// directories run concurrently in one process without mutating the
// process's current directory; each resolves its own relative main file,
// relative `-I` header, and relative `-include` header. Fails with
// process-wide `set_current_dir`; must pass 20x in a row.
#[test]
fn s8_4_two_directories_concurrently() {
    use std::sync::{Arc, Barrier};

    let before_cwd = std::env::current_dir().unwrap();
    let base = case_scratch::Scratch::from_root(common::work_root, "slip-kiln-two-dirs").unwrap();
    let _ = std::fs::remove_dir_all(&base);
    let dir_a = base.join("dir_a");
    let dir_b = base.join("dir_b");
    std::fs::create_dir_all(dir_a.join("inc")).unwrap();
    std::fs::create_dir_all(dir_b.join("inc")).unwrap();
    let dir_a = std::fs::canonicalize(&dir_a).unwrap();
    let dir_b = std::fs::canonicalize(&dir_b).unwrap();

    let h_a = dir_a.join("inc/val.h");
    let h_b = dir_b.join("inc/val.h");
    let def_a = dir_a.join("inc/defs.h");
    let def_b = dir_b.join("inc/defs.h");
    std::fs::write(&h_a, "constexpr int VAL = 11;\n").unwrap();
    std::fs::write(&h_b, "constexpr int VAL = 22;\n").unwrap();
    std::fs::write(&def_a, "#define EXPECTED 11\n").unwrap();
    std::fs::write(&def_b, "#define EXPECTED 22\n").unwrap();
    let main_src =
        "#include <val.h>\nstatic_assert(VAL == EXPECTED, \"wrong dir\");\nint x = VAL;\n";
    let main_a = dir_a.join("main.cpp");
    let main_b = dir_b.join("main.cpp");
    std::fs::write(&main_a, main_src).unwrap();
    std::fs::write(&main_b, main_src).unwrap();

    let obs_a =
        observer(&dir_a, &["c++", "-std=c++20", "-Iinc", "-include", "inc/defs.h", "main.cpp"]);
    let obs_b =
        observer(&dir_b, &["c++", "-std=c++20", "-Iinc", "-include", "inc/defs.h", "main.cpp"]);
    let want_a = refs(&[&def_a, &h_a, &main_a]);
    let want_b = refs(&[&def_b, &h_b, &main_b]);

    for round in 0..8u64 {
        let barrier = Arc::new(Barrier::new(2));
        let (b1, b2) = (Arc::clone(&barrier), Arc::clone(&barrier));
        let (oa, ob) = (&obs_a, &obs_b);
        let (sa, sb) = std::thread::scope(|s| {
            let ta = s.spawn(move || {
                b1.wait();
                parse_observer(oa, Phase::Map, round).expect("dir_a")
            });
            let tb = s.spawn(move || {
                b2.wait();
                parse_observer(ob, Phase::Map, round).expect("dir_b")
            });
            (ta.join().unwrap(), tb.join().unwrap())
        });
        assert_eq!(sa.outcome.status, Status::Ok, "round {round} dir_a: {:?}", sa.outcome);
        assert_eq!(sb.outcome.status, Status::Ok, "round {round} dir_b: {:?}", sb.outcome);
        assert_eq!(sa.inputs.as_ref(), Some(&want_a), "round {round} dir_a inputs");
        assert_eq!(sb.inputs.as_ref(), Some(&want_b), "round {round} dir_b inputs");
    }

    assert_eq!(std::env::current_dir().unwrap(), before_cwd, "process current_dir must not change");
    let _ = std::fs::remove_dir_all(&base);
}

// WP-148 fix round 1 (item 1, M6): `-working-directory` in either spelling
// (`-working-directory=sub` or `-working-directory sub`) is refused by both
// `KilnCheck` and `parse_observer_with` (`slip_kiln::check::not_modelled`), so
// relative lookup entries never diverge from `Command.directory`.
#[test]
fn s6_2_working_directory_flag_is_refused() {
    use slip_cdb::check::Rejection;

    let base = case_scratch::Scratch::from_root(common::work_root, "slip-kiln-wd-flag").unwrap();
    let _ = std::fs::remove_dir_all(&base);
    std::fs::create_dir_all(base.join("sub/generated")).unwrap();
    let base = std::fs::canonicalize(&base).unwrap();
    let main = base.join("sub/main.cpp");
    std::fs::write(base.join("sub/generated/h.h"), "constexpr int H = 1;\n").unwrap();
    std::fs::write(&main, "#include <h.h>\nint x = H;\n").unwrap();
    let main_s = main.to_str().unwrap();

    let cases: [(&[&str], &str); 2] = [
        (
            &["c++", "-std=c++20", "-working-directory=sub", "-Igenerated", "-nostdinc", main_s],
            "-working-directory=sub",
        ),
        (
            &["c++", "-std=c++20", "-working-directory", "sub", "-Igenerated", "-nostdinc", main_s],
            "-working-directory",
        ),
    ];
    let mut opts = ParseOptions::default();
    opts.lookups = true;
    for (argv, expected_flag) in cases {
        let obs = observer(&base, argv);
        assert_eq!(
            KilnCheck.check(&obs.command, main_s.as_bytes()),
            Err(Rejection::UnsupportedFlag(expected_flag.into())),
            "{argv:?}"
        );
        let (shard, seen) =
            parse_observer_with(&obs, Phase::Map, 0, opts, |_| ()).expect("parse_observer_with");
        assert_eq!(shard.outcome.status, Status::Rejected, "{argv:?}: {:?}", shard.outcome);
        assert!(seen.is_none(), "{argv:?}: refused unit must not run closure");
        assert!(
            shard.outcome.message.contains("-working-directory is not supported by Slip"),
            "{argv:?}: {:?}",
            shard.outcome
        );
    }
    let _ = std::fs::remove_dir_all(&base);
}

// WP-148 item 3 (Kiln WP-2320): relative cost of `ParseOptions::written`
// (`FrontEndOptions::written_refs` + `-fkiln-decl-extents`) vs default parse
// on three large C++ inputs in the repository (debug build, relative ratios).
#[test]
#[ignore = "a measure: --ignored --nocapture"]
fn measure_written_refs_cost() {
    let repo = std::fs::canonicalize(Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).unwrap();
    let res_inc = repo.join("resource/include");
    let res_inc_s = res_inc.to_str().unwrap().to_owned();
    let cases: [(&str, PathBuf, Vec<String>); 3] = [
        (
            "resource/examples/swap_arguments.cpp",
            repo.join("resource/examples"),
            vec![
                "c++".into(),
                "-std=c++26".into(),
                "-I".into(),
                res_inc_s,
                "swap_arguments.cpp".into(),
            ],
        ),
        (
            "kiln/tests/conformance/ext.gnu.builtins/overflow-constexpr.cpp",
            repo.join("kiln/tests/conformance/ext.gnu.builtins"),
            vec!["c++".into(), "-std=c++26".into(), "overflow-constexpr.cpp".into()],
        ),
        (
            "crates/slip_digest/tests/equal/_/name-value-default-reach-large/a.cpp",
            repo.join("crates/slip_digest/tests/equal/_/name-value-default-reach-large"),
            vec!["c++".into(), "-std=c++20".into(), "a.cpp".into()],
        ),
    ];
    for (label, dir, argv) in &cases {
        let dir = std::fs::canonicalize(dir).unwrap();
        let argv_refs: Vec<&str> = argv.iter().map(String::as_str).collect();
        let obs = observer(&dir, &argv_refs);
        let mut with_opt = ParseOptions::default();
        with_opt.written = true;
        // One warm-up each, then 3 alternating pairs.
        let (s0, _) =
            parse_observer_with(&obs, Phase::Map, 0, ParseOptions::default(), |_| ()).unwrap();
        assert_eq!(s0.outcome.status, Status::Ok, "{label}: {:?}", s0.outcome);
        let (s1, _) = parse_observer_with(&obs, Phase::Map, 0, with_opt, |_| ()).unwrap();
        assert_eq!(s1.outcome.status, Status::Ok, "{label} (written): {:?}", s1.outcome);
        assert_eq!(s0, s1, "{label}: shard must not depend on ParseOptions::written");
        let mut without_s = Vec::new();
        let mut with_s = Vec::new();
        for _ in 0..3 {
            let t0 = std::time::Instant::now();
            parse_observer_with(&obs, Phase::Map, 0, ParseOptions::default(), |_| ()).unwrap();
            without_s.push(t0.elapsed());
            let t1 = std::time::Instant::now();
            parse_observer_with(&obs, Phase::Map, 0, with_opt, |_| ()).unwrap();
            with_s.push(t1.elapsed());
        }
        without_s.sort_unstable();
        with_s.sort_unstable();
        let med_off = without_s[1].as_secs_f64();
        let med_on = with_s[1].as_secs_f64();
        let ratio = med_on / med_off;
        let pct = (ratio - 1.0) * 100.0;
        let tokens = s0.counters.iter().find(|c| c.name == "pp.tokens").map_or(0, |c| c.value);
        let files = s0.counters.iter().find(|c| c.name == "inputs.files").map_or(0, |c| c.value);
        println!(
            "MEASURE {label}: files={files} tokens={tokens} ratio={ratio:.3}x ({pct:+.1}%) [raw medians: off={:.1}ms on={:.1}ms]",
            med_off * 1e3,
            med_on * 1e3,
        );
    }
}

/// WP-216 round 3, MF-1: limit (iii) on an imported image cannot be built
/// as a fixture at this Kiln pin. A module interface whose global module
/// fragment holds a `-D` skipped group with an `#include`, precompiled
/// with a declaration image and imported, leaves no conditional in the
/// importer's record: the importer does not preprocess the image, and
/// `PpRecord::image` records only the module, the import location and the
/// image's file table. So `Inclusions::imported_skipped_conds` is empty,
/// and `IncContext::Imported` is reached only for a conditional whose `#`
/// lies in an image's file and in no entered inclusion, which no fixture
/// makes (`slip_digest` tests the branch on a fabricated row instead:
/// `wp216_r3_limit_iii_in_an_imported_image`). KNOWN LIMIT, pinned: when
/// Kiln carries an image's conditionals, this fails; then make the fixture
/// a `slip_digest` test of limit (iii) and delete this one.
#[test]
fn known_limit_wp216_r3_an_imported_image_carries_no_conditional() {
    let fx = Fixture::new("wp216-r3-image");
    fx.write("x.h", "namespace acme { struct T { int v; }; }\n");
    let iface = fx.write(
        "m.cppm",
        "module;\n#ifndef CMD_M\n#include \"x.h\"\n#endif\nexport module m;\nexport int v = 42;\n",
    );
    fx.write("u.cpp", "import m;\nint f() { return v; }\n");
    let pcm = fx.root.join("m.pcm");
    let args: Vec<String> = [
        "-std=c++20",
        "-DCMD_M",
        "-fkiln-bmi-image",
        "--precompile",
        iface.to_str().unwrap(),
        "-o",
        pcm.to_str().unwrap(),
    ]
    .into_iter()
    .map(str::to_owned)
    .collect();
    let io = kiln_driver::Io {
        stdout: Box::new(std::io::sink()),
        stderr: kiln_driver::SharedWriter::new(std::io::sink()),
        stdin: Box::new(std::io::empty()),
    };
    assert_eq!(kiln_driver::run_as("kiln++", &args, io), 0, "precompiling m.cppm");
    let fmod = format!("-fmodule-file=m={}", pcm.display());
    let o = fx.observer(".", &["c++", "-std=c++20", "-DCMD_M", "-fkiln-bmi-image", &fmod, "u.cpp"]);
    let mut opts = ParseOptions::default();
    opts.pp_record = true;
    let (shard, seen) = parse_observer_with(&o, Phase::Verify, 1, opts, |unit| {
        let inc = unit.inclusions().expect("pp_record");
        (inc.imported_skipped_conds.len(), inc.main_skipped_conds.len(), inc.incomplete)
    })
    .expect("parse_observer_with");
    assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
    assert_eq!(seen, Some((0, 0, false)), "the image's skipped group is not in the record");
}

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;

/// WP-267 review N-4: substitution keys on the module path. An importer
/// parsed with the written table (so with keys, `parse.rs`) that builds
/// a module from its declaration image records what the image lacks:
/// no table, `Unrecorded::Module`; the table without keys,
/// `Unrecorded::ModuleKeys` (Kiln `spec/ast.md` §18.14.5), which the
/// digest turns into its `substitution/module-keys` sentinel
/// (`slip_digest/tests/subst_partial_match.rs` `fail_closed_module_keys`);
/// table and keys, neither. A module the image cannot carry (here, one
/// with a partial specialisation) gets no image: the importer replays
/// its source, with keys, and nothing is missing. (PCH is out of reach:
/// an observer with a PCH is refused before any unit is made, `check.rs`.)
#[test]
fn wp267_module_image_without_keys_is_recorded() {
    use slip_kiln::fresh_name::{Rename, facts};
    use slip_kiln::kiln::ast::written_refs::Unrecorded;
    let fx = Fixture::new("wp267-module-keys");
    // Kiln's `written_refs_carry.rs` module: one the image carries.
    let carried = "export module m;\n\
                   export namespace m { inline int one() { return 1; } }\n\
                   export inline int two() { return m::one() + 1; }\n";
    let replayed = "export module m;\n\
                    export struct X { int m; };\n\
                    export template <class T, class = void> struct PS { static constexpr int v = 0; };\n\
                    export template <class T> struct PS<T, decltype(T::m, void())> { static constexpr int v = 1; };\n\
                    export int w = PS<X>::v;\n";
    fx.write("c/m.cppm", carried);
    fx.write("c/u.cpp", "import m;\nint f() { return m::one(); }\n");
    fx.write("r/m.cppm", replayed);
    fx.write("r/u.cpp", "import m;\nint f() { return w + PS<X>::v; }\n");
    let precompile = |dir: &str, flags: &[&str], out: &str| {
        let iface = fx.root.join(dir).join("m.cppm");
        let pcm = fx.root.join(dir).join(out);
        let mut args: Vec<String> = ["-std=c++20", "-fkiln-bmi-image"].map(str::to_owned).to_vec();
        args.extend(flags.iter().map(ToString::to_string));
        args.extend(
            [
                "-x",
                "c++-module",
                "--precompile",
                iface.to_str().unwrap(),
                "-o",
                pcm.to_str().unwrap(),
            ]
            .map(str::to_owned),
        );
        let io = kiln_driver::Io {
            stdout: Box::new(std::io::sink()),
            stderr: kiln_driver::SharedWriter::new(std::io::sink()),
            stdin: Box::new(std::io::empty()),
        };
        assert_eq!(kiln_driver::run_as("kiln++", &args, io), 0, "precompiling {dir}/{out}");
        pcm
    };
    // `(keys on, the module's gaps as "Module"/"ModuleKeys", keys)`.
    let observe = |dir: &str, pcm: &Path| {
        let fmod = format!("-fmodule-file=m={}", pcm.display());
        let o = fx.observer(dir, &["c++", "-std=c++20", "-fkiln-bmi-image", &fmod, "u.cpp"]);
        let mut opts = ParseOptions::default();
        opts.written = true;
        let (shard, seen) = parse_observer_with(&o, Phase::Verify, 1, opts, |unit| {
            let refs = &unit.ast().written_refs;
            let gaps: Vec<&'static str> = refs
                .unrecorded()
                .iter()
                .map(|u| match u {
                    Unrecorded::Module { module, .. } if module == "m" => "Module",
                    Unrecorded::ModuleKeys { module, .. } if module == "m" => "ModuleKeys",
                    _ => "other",
                })
                .collect();
            // WP-948: such a unit is not one that the records decide.
            let rename =
                Rename { was: "one", now: "uno", namespace: false, wrote: &|_, _, _| false };
            let records = facts(unit, &rename).records;
            let gap = records.why == "a part of the unit has no recorded names";
            assert_eq!(gap, !gaps.is_empty(), "{records:?}");
            (refs.subst_keys_on(), gaps, refs.subst_keys().count())
        })
        .expect("parse_observer_with");
        assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
        seen.expect("a unit")
    };
    let keyed = ["-fkiln-written-refs", "-fkiln-written-ref-keys"];
    let bare = precompile("c", &[], "bare.pcm");
    assert_eq!(observe("c", &bare), (true, vec!["Module"], 0), "carried, no table");
    let plain = precompile("c", &["-fkiln-written-refs"], "plain.pcm");
    assert_eq!(observe("c", &plain), (true, vec!["ModuleKeys"], 0), "carried, no keys");
    let keys = precompile("c", &keyed, "keys.pcm");
    assert_eq!(observe("c", &keys), (true, vec![], 0), "carried, keys");
    for (flags, out) in [(&[][..], "bare.pcm"), (&["-fkiln-written-refs"][..], "plain.pcm")] {
        let pcm = precompile("r", flags, out);
        assert_eq!(observe("r", &pcm), (true, vec![], 1), "replayed {out}: keys from the source");
    }
}

/// WP-525 (Kiln WP-5473): `ParseOptions::discard_marks` always passes explicit
/// `Some(bool)` to Kiln so the migrated codebase's command line cannot flip
/// marks on or off; switching marks off drops discarded-only marks while
/// keeping substitution keys, rows, and `spec_misses` (including
/// `DiscardedNoKey`) identical.
const WP525_SPEC_MISS_SHAPES: &str = r"
struct S { struct X { int m; }; };
template <class T> inline int inst_body(T) {
  auto l = [] { return requires(typename T::X p) { p.m; }; };
  typename T::X o{};
  return l() + o.m;
}
inline int r_inst = inst_body(S{});

namespace rep_ns { struct Tag {}; }
template <class T>
auto rep_probe(T t) -> decltype(first_fn(t), second_fn(t), 0) { return 1; }
inline int rep_probe(...) { return 0; }
inline int r_rep_a = rep_probe(rep_ns::Tag{});
namespace rep_ns { int first_fn(Tag); }
inline int r_rep_b = rep_probe(rep_ns::Tag{});

struct DnkTag {};
template <class T, class L = decltype([]{})>
auto dnk_miss_fn(int) -> typename T::missing;
template <class T> long dnk_miss_fn(...);
inline int r_dnk = sizeof(dnk_miss_fn<DnkTag>(0));
";

type Wp525Seen = (usize, String, String, Vec<bool>, usize);

fn wp525_snapshot(unit: &Unit<'_>) -> Wp525Seen {
    let refs = &unit.ast().written_refs;
    let keys: Vec<String> = refs
        .subst_keys()
        .map(|(id, k)| {
            format!(
                "{k:?} rows={:?} root={:?} places={:?}",
                refs.subst_rows(id),
                refs.subst_root(id),
                refs.subst_attempt_places(id)
            )
        })
        .collect();
    let misses = format!("{:?}", refs.spec_misses());
    let dnk =
        refs.spec_misses().iter().filter(|m| format!("{:?}", m.frame) == "DiscardedNoKey").count();
    (
        refs.subst_discard_marked_len(),
        keys.join("\n"),
        misses,
        refs.subst_certified(unit.ast()),
        dnk,
    )
}

#[test]
fn wp525_discard_marks_overrides_command_line_and_keeps_keys_identical() {
    let base_src = r#"
struct Str { Str(const char *); };
struct Meta {};
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class F> using result_t = decltype(static_cast<F &>(*(F *)0)());
template <class From, class To> struct is_convertible {
  static constexpr bool value = __is_convertible_to(From, To);
};
template <class F> class fn_ref;
template <class R> class fn_ref<R()> {
public:
  template <class C, class = enable_if_t<is_convertible<result_t<C>, R>::value>>
  fn_ref(C &&) {}
};
template <class T> concept ConvertibleToStr = is_convertible<T, Str>::value;
inline void dispatch(const char *, fn_ref<Str()>) {}
inline void dispatch(const char *, fn_ref<Meta()>) {}
template <class T> requires ConvertibleToStr<T> int pick(T) { return 0; }
inline int pick(...) { return 1; }
void use_trials() { dispatch("a", [] { return Str("x"); }); }
int picked_meta = pick(Meta{});
int picked_str = pick(Str("y"));
"#;
    let src = format!("{base_src}{WP525_SPEC_MISS_SHAPES}");
    let fx = Fixture::new("wp525-discard-marks");
    fx.write("u.cpp", &src);

    let run = |extra_flag: Option<&str>, discard_marks: bool| -> Wp525Seen {
        let mut argv = vec!["c++", "-std=c++20"];
        if let Some(f) = extra_flag {
            argv.push(f);
        }
        argv.push("u.cpp");
        let obs = fx.observer(".", &argv);
        let mut opts = ParseOptions::default();
        opts.written = true;
        opts.discard_marks = discard_marks;
        let (shard, seen) = parse_observer_with(&obs, Phase::Map, 1, opts, wp525_snapshot)
            .expect("parse_observer_with");
        assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
        seen.expect("unit")
    };

    let (on_marks, on_keys, on_misses, on_cert, on_dnk) = run(None, true);
    assert!(on_marks > 0, "fixture must produce at least one discarded-only mark when on");
    assert!(on_dnk > 0, "fixture must produce at least one DiscardedNoKey miss: {on_misses}");

    let (off_marks, off_keys, off_misses, off_cert, off_dnk) = run(None, false);
    assert_eq!(off_marks, 0, "discard_marks=false must record zero discarded-only marks");
    assert_eq!(off_dnk, on_dnk, "DiscardedNoKey miss count must be identical with marks off");
    assert_eq!(off_keys, on_keys, "keys/rows/roots/places must be identical with marks off");
    assert_eq!(off_misses, on_misses, "full spec_misses must be identical with marks off");
    assert_eq!(off_cert, on_cert, "subst_certified must be identical with marks off");

    // Command-line override checks (kills `discard_marks: None` mutant end to end).
    let (cli_on_but_off, cli_on_keys, cli_on_misses, cli_on_cert, cli_on_dnk) =
        run(Some("-fkiln-discard-marks=on"), false);
    assert_eq!(
        cli_on_but_off, 0,
        "Some(false) must override -fkiln-discard-marks=on on the command line"
    );
    assert_eq!(cli_on_dnk, on_dnk);
    assert_eq!(cli_on_keys, on_keys);
    assert_eq!(cli_on_misses, on_misses);
    assert_eq!(cli_on_cert, on_cert);

    let (cli_off_but_on, cli_off_keys, cli_off_misses, cli_off_cert, cli_off_dnk) =
        run(Some("-fkiln-discard-marks=off"), true);
    assert_eq!(
        cli_off_but_on, on_marks,
        "Some(true) must override -fkiln-discard-marks=off on the command line"
    );
    assert_eq!(cli_off_dnk, on_dnk);
    assert_eq!(cli_off_keys, on_keys);
    assert_eq!(cli_off_misses, on_misses);
    assert_eq!(cli_off_cert, on_cert);
}

/// WP-525 (F1): by-outcome verify reads `SpecMissFrame::DiscardedNoKey`. Verify
/// non-vacuously (`dnk > 0`) that keys, rows, roots, attempt places, full
/// `spec_misses`, and `subst_certified` are identical with `discard_marks` on
/// vs off in both `written` and `written_refs` table modes.
#[test]
fn wp525_discarded_no_key_and_keys_identical_marks_on_off() {
    let base_src = r#"
struct Str { Str(const char *); };
struct Meta {};
template <bool B, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class F> using result_t = decltype(static_cast<F &>(*(F *)0)());
template <class From, class To> struct is_convertible {
  static constexpr bool value = __is_convertible_to(From, To);
};
template <class F> class fn_ref;
template <class R> class fn_ref<R()> {
public:
  template <class C, class = enable_if_t<is_convertible<result_t<C>, R>::value>>
  fn_ref(C &&) {}
};
template <class T> concept ConvertibleToStr = is_convertible<T, Str>::value;
inline void dispatch(const char *, fn_ref<Str()>) {}
inline void dispatch(const char *, fn_ref<Meta()>) {}
template <class T> requires ConvertibleToStr<T> int pick(T) { return 0; }
inline int pick(...) { return 1; }
void use_trials() { dispatch("a", [] { return Str("x"); }); }
int picked_meta = pick(Meta{});
int picked_str = pick(Str("y"));
"#;
    let src = format!("{base_src}{WP525_SPEC_MISS_SHAPES}");
    let fx = Fixture::new("wp525-dnk");
    fx.write("u.cpp", &src);

    let run = |written: bool, written_refs: bool, marks: bool| -> Wp525Seen {
        let obs = fx.observer(".", &["c++", "-std=c++20", "u.cpp"]);
        let mut opts = ParseOptions::default();
        opts.written = written;
        opts.written_refs = written_refs;
        opts.discard_marks = marks;
        let (shard, seen) = parse_observer_with(&obs, Phase::Map, 1, opts, wp525_snapshot)
            .expect("parse_observer_with");
        assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
        seen.expect("unit")
    };

    for (written, written_refs) in [(true, false), (false, true)] {
        let on = run(written, written_refs, true);
        let off = run(written, written_refs, false);
        assert!(on.0 > 0, "marks on must record discarded-only marks");
        assert_eq!(off.0, 0, "marks off must record zero discarded-only marks");
        assert!(on.4 > 0, "fixture must produce a DiscardedNoKey miss: {}", on.2);
        assert_eq!(on.1, off.1, "keys/rows/roots/places");
        assert_eq!(on.2, off.2, "spec_misses");
        assert_eq!(on.3, off.3, "subst_certified");
    }
}

/// WP-525 (Kiln WP-5473): a module declaration image built with discard marks
/// on is consumed unchanged by `parse_observer_with` with `discard_marks: false`
/// (and vice versa), producing identical substitution keys, full `spec_misses`
/// (including `DiscardedNoKey`), and `subst_certified` with zero `Unrecorded`
/// gaps or warnings.
#[test]
#[allow(
    clippy::too_many_lines,
    reason = "precompiles two module images and cross-checks all four marks on/off combinations"
)]
fn wp525_module_image_cross_consumes_between_marks_on_and_off() {
    let iface = r"
export module dm_cross;
export struct Str { Str(const char *); };
export struct Meta {};
export template <bool B, class T = void> struct enable_if {};
export template <class T> struct enable_if<true, T> { using type = T; };
export template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
export template <class F> using result_t = decltype(static_cast<F &>(*(F *)0)());
export template <class From, class To> struct is_convertible {
  static constexpr bool value = __is_convertible_to(From, To);
};
export template <class F> class fn_ref;
export template <class R> class fn_ref<R()> {
public:
  template <class C, class = enable_if_t<is_convertible<result_t<C>, R>::value>>
  fn_ref(C &&) {}
};
export template <class T> concept ConvertibleToStr = is_convertible<T, Str>::value;
export inline void dispatch(const char *, fn_ref<Str()>) {}
export inline void dispatch(const char *, fn_ref<Meta()>) {}
export template <class T> requires ConvertibleToStr<T> int pick(T) { return 0; }
export inline int pick(...) { return 1; }
";
    let tu = format!(
        r#"
import dm_cross;
void use_trials() {{ dispatch("a", [] {{ return Str("x"); }}); }}
int picked_meta = pick(Meta{{}});
int picked_str = pick(Str("y"));
{WP525_SPEC_MISS_SHAPES}
"#
    );
    let fx = Fixture::new("wp525-mod-cross");
    let iface_path = fx.write("dm_cross.cppm", iface);
    fx.write("u.cpp", &tu);
    let pcm_on = fx.root.join("dm_cross-on.pcm");
    let pcm_off = fx.root.join("dm_cross-off.pcm");

    for (out, flag) in
        [(&pcm_on, "-fkiln-discard-marks=on"), (&pcm_off, "-fkiln-discard-marks=off")]
    {
        let args = vec![
            "-std=c++20".to_owned(),
            "-fkiln-bmi-image".to_owned(),
            "-fkiln-written-refs".to_owned(),
            "-fkiln-written-ref-keys".to_owned(),
            flag.to_owned(),
            "-x".to_owned(),
            "c++-module".to_owned(),
            "--precompile".to_owned(),
            iface_path.to_str().unwrap().to_owned(),
            "-o".to_owned(),
            out.to_str().unwrap().to_owned(),
        ];
        let io = kiln_driver::Io {
            stdout: Box::new(std::io::sink()),
            stderr: kiln_driver::SharedWriter::new(std::io::sink()),
            stdin: Box::new(std::io::empty()),
        };
        assert_eq!(kiln_driver::run_as("kiln++", &args, io), 0, "precompiling module with {flag}");
    }

    let observe = |pcm: &Path, discard_marks: bool| -> Wp525Seen {
        let fmod = format!("-fmodule-file=dm_cross={}", pcm.display());
        let obs = fx.observer(".", &["c++", "-std=c++20", "-fkiln-bmi-image", &fmod, "u.cpp"]);
        let mut opts = ParseOptions::default();
        opts.written = true;
        opts.discard_marks = discard_marks;
        let (shard, seen) = parse_observer_with(&obs, Phase::Map, 1, opts, |unit| {
            let refs = &unit.ast().written_refs;
            assert!(
                refs.unrecorded().is_empty(),
                "unexpected unrecorded gaps: {:?}",
                refs.unrecorded()
            );
            wp525_snapshot(unit)
        })
        .expect("parse_observer_with");
        assert_eq!(shard.outcome.status, Status::Ok, "{:?}", shard.outcome);
        seen.expect("unit")
    };

    let (on_on_marks, on_on_keys, on_on_misses, on_on_cert, on_on_dnk) = observe(&pcm_on, true);
    assert!(on_on_marks > 0, "on->on must record discarded-only marks");
    assert!(on_on_dnk > 0, "module-image fixture must produce DiscardedNoKey miss: {on_on_misses}");

    let (on_off_marks, on_off_keys, on_off_misses, on_off_cert, on_off_dnk) =
        observe(&pcm_on, false);
    assert_eq!(on_off_marks, 0, "on->off must record zero discarded-only marks");
    assert_eq!(on_off_dnk, on_on_dnk);
    assert_eq!(on_off_keys, on_on_keys);
    assert_eq!(on_off_misses, on_on_misses);
    assert_eq!(on_off_cert, on_on_cert);

    let (off_on_marks, off_on_keys, off_on_misses, off_on_cert, off_on_dnk) =
        observe(&pcm_off, true);
    assert_eq!(off_on_marks, on_on_marks, "off->on must match on->on marks");
    assert_eq!(off_on_dnk, on_on_dnk);
    assert_eq!(off_on_keys, on_on_keys);
    assert_eq!(off_on_misses, on_on_misses);
    assert_eq!(off_on_cert, on_on_cert);

    let (off_off_marks, off_off_keys, off_off_misses, off_off_cert, off_off_dnk) =
        observe(&pcm_off, false);
    assert_eq!(off_off_marks, 0);
    assert_eq!(off_off_dnk, on_on_dnk);
    assert_eq!(off_off_keys, on_on_keys);
    assert_eq!(off_off_misses, on_on_misses);
    assert_eq!(off_off_cert, on_on_cert);
}
