//! Skipped `#include`s of read-only files, migrated end to end
//! (`spec/landed/verify/WP-242.md`, `spec/verify.md` §2.1 limit (iii)). A
//! read-only library `dep/` has a group that its own build enters and no
//! command of the run does. When that group includes an owned header, the
//! library's build reads the moved code, and no reader of the run says so.
//!
//! The programs whose answer is the point run at C++17, C++20 and C++23
//! ([`Program::full`]), the others, which vary only what the walk of one
//! reader records, at C++20 alone; each on the judged engine, then with site
//! ladders, then in the ordinary mode. Each is built with the library's own
//! source, and its exit code is taken before and after the published change,
//! with clang and, where one is installed, g++.
use super::wp636_stays::{control, stays};
use super::*;
use slip_model::Shard;

#[path = "skipped_includes/flipped.rs"]
mod flipped;
#[path = "skipped_includes/groups.rs"]
mod groups;
#[path = "skipped_includes/left_out.rs"]
mod left_out;
#[path = "skipped_includes/other_language.rs"]
mod other_language;

const STANDARDS: [&str; 3] = ["c++17", "c++20", "c++23"];
const ENGINE: [&str; 3] = ["--judged-control", "--judge-rounds", "40"];
const LADDERS: [&str; 3] = ["--site-ladders", "--judge-rounds", "10"];
/// The run counts with builds that its database does not show
/// (`spec/migrate.md` §1.1).
const OPEN: &[&str] = &["--open-world"];
const MODES: [&[&str]; 3] = [&ENGINE, &LADDERS, &[]];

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
/// sources, and those of the library's own build. An `@` in a flag or a file
/// is the source tree.
#[expect(clippy::struct_excessive_bools, reason = "each is one independent switch of a test")]
struct Program<'a> {
    files: Vec<(&'a str, String)>,
    /// Flags of `code/m.cpp` and of `code/own/own.cpp`.
    flags: [&'a [&'a str]; 2],
    library: Option<&'a [&'a str]>,
    /// Flags of the compilers that take the values, for the owned sources,
    /// where the run's lead to a system root of the test; else the run's.
    compiled: Option<&'a [&'a str]>,
    /// The library's own source is a reader of the run.
    listed: bool,
    /// Flags that the owned sources get in another configuration of the
    /// program, whose value is taken too; none when empty.
    other: &'a [&'a str],
    /// A second command of `code/m.cpp`, with those flags, is in the run.
    other_listed: bool,
    rebuilt: &'a [&'a str],
    /// Commands of the database that Slip does not read, each with its file
    /// last.
    unread: Vec<Vec<String>>,
    /// The run stops with a usage error: no summary, nothing published.
    stops: bool,
    /// Further owned sources, with the flags of `code/m.cpp`.
    more: &'a [&'a str],
    /// Every standard.
    full: bool,
    /// Its values are clang's alone: g++ 14 has no `#embed`.
    clang_only: bool,
    /// Its values are taken with g++ 13 too, where that is installed.
    old_gcc: bool,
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
        compiled: None,
        listed: false,
        other: &[],
        other_listed: false,
        rebuilt: &[],
        unread: Vec::new(),
        stops: false,
        more: &[],
        full: false,
        clang_only: false,
        old_gcc: false,
    }
}

const NAMES_OWNED: &str = "#if DEP_USES_OWN\n#include \"own/own.h\"\n#endif\n";

/// What one migration did.
struct Did {
    code: i32,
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

/// The program's exit code by clang, and by the first g++ of each list of
/// `names` where there is one.
fn values(
    root: &Path,
    src: &Path,
    units: &[(&str, &[&str])],
    std: &str,
    names: &[&[&str]],
) -> Vec<i32> {
    let clang = |link: bool| {
        let oracle = oracle::oracle();
        if link { oracle.link() } else { oracle.compile() }
    };
    let mut out = vec![value(root, src, units, std, &clang)];
    for gxx in names.iter().filter_map(|names| oracle::find_subject(names)) {
        out.push(value(root, src, units, std, &|_| {
            let mut c = gxx.command();
            // It starts the assembler and the linker by name.
            c.env("PATH", std::env::var_os("PATH").unwrap());
            c
        }));
    }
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
        if is_c(file) {
            c.args(["-x", "c"])
        } else {
            c.arg(format!("-std={std}"))
        };
        c.arg("-w");
        c.args(flags.iter().map(|f| f.replace('@', src.to_str().unwrap())));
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

/// Commands for [`Program::unread`].
fn words(commands: &[&str]) -> Vec<Vec<String>> {
    commands.iter().map(|c| c.split(' ').map(str::to_owned).collect()).collect()
}

/// `gcc` compiles it as C, with no `-std`.
fn is_c(file: &str) -> bool {
    Path::new(file).extension().is_some_and(|e| e == "c")
}

fn copy_tree(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap() {
        let entry = entry.unwrap();
        let (path, at) = (entry.path(), to.join(entry.file_name()));
        let kind = entry.file_type().unwrap();
        if kind.is_dir() {
            copy_tree(&path, &at);
        } else if kind.is_symlink() {
            std::os::unix::fs::symlink(fs::read_link(&path).unwrap(), &at).unwrap();
        } else {
            fs::copy(&path, &at).unwrap();
        }
    }
}

impl Program<'_> {
    /// The names of each g++ that its values are taken with.
    fn gxx(&self) -> &'static [&'static [&'static str]] {
        match (self.clang_only, self.old_gcc) {
            (true, _) => &[],
            (false, false) => &[&["g++-14", "g++"]],
            (false, true) => &[&["g++-14", "g++"], &["g++-13"]],
        }
    }

    fn with(mut self, file: &'static str, text: &str) -> Self {
        self.files.retain(|(f, _)| *f != file);
        self.files.push((file, text.to_owned()));
        self
    }

    /// The entries of the compilation database, for the sources in `at`.
    fn entries<'u>(
        &self,
        at: &str,
        std: &str,
        units: impl Iterator<Item = &'u (&'u str, &'u [&'u str])>,
    ) -> Vec<String> {
        let entry = |file: &str, argv: Vec<String>| {
            // `@@` begins a response file.
            let word = |w: &String| match w.strip_prefix("@@") {
                Some(rest) => format!("\"@{at}{rest}\""),
                None => format!("\"{}\"", w.replace('@', at)),
            };
            let argv: Vec<_> = argv.iter().map(word).collect();
            let argv = argv.join(", ");
            format!("{{\"directory\": \"{at}\", \"file\": \"{file}\", \"arguments\": [{argv}]}}")
        };
        let read = units.filter(|(file, _)| self.listed || !file.starts_with("dep/"));
        let read = read.map(|(file, flags)| {
            let mut argv = if is_c(file) {
                vec!["gcc".to_owned()]
            } else {
                let compiler = oracle::oracle().as_command_word().to_str().unwrap();
                vec![compiler.to_owned(), format!("-std={std}")]
            };
            argv.extend(["-I@/code".to_owned(), "-I@".to_owned()]);
            argv.extend(flags.iter().map(|&flag| flag.to_owned()));
            argv.extend(["-c".to_owned(), format!("@/{file}")]);
            entry(&format!("{at}/{file}"), argv)
        });
        let unread = self
            .unread
            .iter()
            .map(|argv| entry(&argv.last().unwrap().replace('@', at), argv.clone()));
        read.chain(unread).collect()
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
                fs::write(path, text.replace('@', src.to_str().unwrap())).unwrap();
            }
        }
        let mut units = vec![("code/m.cpp", self.flags[0]), ("code/own/own.cpp", self.flags[1])];
        units.extend(self.more.iter().map(|file| (*file, self.flags[0])));
        units.extend(self.library.map(|flags| ("dep/dep.cpp", flags)));
        let other = [self.flags[0], self.other].concat();
        let mut other_units = units.clone();
        for unit in &mut other_units {
            if unit.0 == "code/m.cpp" || self.more.contains(&unit.0) {
                unit.1 = &other;
            }
        }
        let second = self.other_listed.then_some(other_units[0]);
        let entries = self.entries(src.to_str().unwrap(), std, units.iter().chain(&second));
        let db = root.join("compile_commands.json");
        fs::write(&db, format!("[{}]", entries.join(",\n"))).unwrap();
        let gxx = self.gxx();
        let both = |src: &Path| {
            let other = !self.other.is_empty();
            let other = other.then(|| values(&root, src, &other_units, std, gxx));
            let mut units = units.clone();
            for unit in units.iter_mut().filter(|unit| unit.0.starts_with("code/")) {
                unit.1 = self.compiled.unwrap_or(unit.1);
            }
            (values(&root, src, &units, std, gxx), other.unwrap_or_default())
        };
        let (before, other_before) = both(&src);
        let mut args = os(&["migrate", "run", "--from", "legacy", "--to", "acme", "-j", "1"]);
        let options: Vec<_> =
            options.iter().map(|o| o.replace("@/", &format!("{}/", src.display()))).collect();
        args.extend(options.iter().map(OsString::from));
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
        if self.stops {
            assert_eq!(code, 2, "{name} {std}: {text}");
            assert!(!patch.exists() && !summary.exists(), "{name} {std}: {text}");
            let (summary, patch) = (Value::Null, String::new());
            let (after, other_after) = (None, None);
            return Did { code, summary, text, patch, before, after, other_before, other_after };
        }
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
        Did { code, summary, text, patch, before, after, other_before, other_after }
    }

    fn full(mut self) -> Self {
        self.full = true;
        self
    }

    /// Its runs under `options`.
    fn every(&self, name: &str, options: &[&str], check: impl Fn(&str, &Did)) {
        let standards = if self.full { &STANDARDS[..] } else { &["c++20"][..] };
        for std in standards {
            for mode in MODES {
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

    /// Published in the closed world, where `rows` skipped includes of owned
    /// code are listed and stop nothing.
    fn listed(&self, name: &str, rows: usize) {
        for mode in MODES {
            let (what, did) = (format!("{name} {mode:?}"), self.migrate(name, "c++20", mode));
            assert!(did.after.is_some(), "{what}: {}", did.text);
            assert!(did.text.contains("\nworld: closed\n"), "{what}: {}", did.text);
            let answers: Vec<_> =
                named(&did.summary).iter().map(|row| get_str(row, "answer").unwrap()).collect();
            assert_eq!(answers, vec!["closed world"; rows], "{what}: {}", did.text);
            did.rests_on_the_declaration(&what, rows as u64);
        }
    }

    /// Not published in the open world, because the include `written` in
    /// `file` at `line` names `target` (empty: a macro); the run says so and
    /// names the way out. In the closed world it is [`Self::listed`], which a
    /// test of its own runs.
    fn refused(&self, name: &str, (file, line): (&str, u64), written: &str, target: &str) {
        self.every(name, OPEN, |what, did| {
            did.publishes_nothing(what);
            did.rests_on_the_declaration(what, 0);
            let row = did.only(what, (file, line), written, target);
            assert_eq!(get_str(row, "answer"), Some("refused"), "{what}");
            // The engine judges the reader and finds no edit to blame. All that
            // the reader reads stays (WP-636), and the gate refuses the include
            // all the same.
            let engine = what.contains(ENGINE[0]);
            let stop = if engine { "gate_rejected" } else { "unattributed_ownership" };
            if engine {
                let kept = stays(&did.summary);
                let [(units, "inputs", _)] = &kept[..] else { panic!("{what}: {kept:?}") };
                assert_eq!(units, &["legacy::size(int)"], "{what}");
            }
            assert_eq!(get_str(&did.summary, "stop_reason"), Some(stop), "{what}: {}", did.text);
            let place = format!("/{file}:{line}:");
            let directive = get_str(row, "directive").unwrap();
            let said = format!("skipped {directive} {written} at ");
            assert!(did.text.contains(&said), "{}", did.text);
            assert!(did.text.contains(&place) && did.text.contains(target), "{}", did.text);
            assert!(
                did.text.contains(
                    "leave out `--open-world`: the closed world says that no other build exists"
                ),
                "{}",
                did.text
            );
            assert!(did.text.contains("put it there first"), "{}", did.text);
            // The stop itself names the include too.
            let stops = did.summary.get("refutations").and_then(Value::as_array).unwrap();
            let named = stops.iter().any(|stop| {
                get_str(stop, "cause") == Some("ownership_pending")
                    && get_str(stop, "include") == Some(written)
                    && get_str(stop, "target").is_some_and(|said| said.ends_with(target))
            });
            assert!(named, "{what}: {stops:?}");
        });
    }
}

/// A program that one skipped include stops in the open world, by the name of
/// its run, with the include's place, its operand and the file it names.
type Stopped = (String, Program<'static>, (&'static str, u64), &'static str, &'static str);

/// Each of `cases` is refused in the open world.
fn all_refused(cases: Vec<Stopped>) {
    for (name, program, at, written, target) in cases {
        program.refused(&name, at, written, target);
    }
}

/// Each of `cases` is published in the closed world, with its include listed.
fn all_listed(cases: Vec<Stopped>) {
    for (name, program, ..) in cases {
        program.listed(&name, 1);
    }
}

/// Whether the run `what` publishes only what the judge accepted.
fn judged(what: &str) -> bool {
    what.contains("--judge-rounds")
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

    /// No patch and no changed file, whatever the stop is called.
    fn publishes_nothing(&self, what: &str) {
        assert!(self.after.is_none() && self.patch.is_empty(), "{what}: published {}", self.patch);
        let changed = self.summary.get("changed_files").and_then(Value::as_array).unwrap();
        assert!(changed.is_empty(), "{what}: {changed:?}");
    }

    /// Nothing published. In a judged mode that is because a reader is not
    /// accepted, and the engine ends with `judged`; `row` is a part that every
    /// row of the reader has.
    fn is_withheld(&self, what: &str, judged: &str, row: Option<&str>) {
        self.publishes_nothing(what);
        let engine = what.contains(ENGINE[0]);
        let stop = if engine { judged } else { "reader_not_accepted" };
        assert_eq!(get_str(&self.summary, "stop_reason"), Some(stop), "{what}: {}", self.text);
        let Some(row) = row.filter(|_| engine) else { return };
        for said in self.rows(what) {
            let post = said.get("evidence").and_then(|e| get_str(e.get("post")?, "what")).unwrap();
            assert!(post.contains(row), "{what}: {post}");
        }
    }

    /// The rows of the one reader for which the engine refused its first image.
    fn rows(&self, what: &str) -> &[Value] {
        let rounds = rounds_of(&self.summary);
        let control = rounds.last().and_then(|r| r.get("site_ladders")?.get("judged_control"));
        let first = control.and_then(|c| c.get("stays")?.as_array()?.first()).unwrap();
        let readers = first.get("unpublished").and_then(|u| u.get("readers")?.as_array()).unwrap();
        let [reader] = readers else { panic!("{what}: {readers:?}") };
        let rows = reader.get("rows").and_then(Value::as_array).unwrap();
        assert!(!rows.is_empty(), "{what}");
        rows
    }

    /// The readers the last publication gate did not accept.
    fn unverified(&self) -> Option<u64> {
        get_u64(rounds_of(&self.summary).last()?.get("publication")?, "unverified")
    }

    /// The names of the read-only files a skipped include names and no
    /// reader of the run reads.
    fn unread(&self) -> Vec<&str> {
        let said = self.summary.get("skipped_includes").and_then(|s| s.get("unread_files"));
        let mut names = Vec::new();
        for file in said.and_then(Value::as_array).unwrap_or_default() {
            let Value::Str(path) = file else { panic!("{file:?}") };
            names.push(path.rsplit('/').next().unwrap());
        }
        names
    }

    /// The places that rest on the declaration that no other build exists: a
    /// line when there is one, and a number.
    fn rests_on_the_declaration(&self, what: &str, places: u64) {
        let said: Vec<_> =
            self.text.lines().filter(|l| l.contains("rest on the declaration")).collect();
        let line = format!("closed world: {places} place(s) rest on the declaration");
        assert_eq!(said, vec![&*line; usize::from(places > 0)], "{what}: {}", self.text);
        let number = self.summary.get("skipped_includes");
        let number = number.map(|s| get_u64(s, "closed_world_places").unwrap());
        assert_eq!(number.unwrap_or(0), places, "{what}");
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

/// The program that calls a library of a header alone.
const TWICE: &str = "#include \"own/own.h\"\n#include \"dep/dep.h\"\n\
                     int main() { return dep::twice(legacy::size(1)); }\n";

/// A program whose library has a header alone.
fn header_only(dep_h: &str) -> Program<'static> {
    let files = vec![("code/m.cpp", TWICE.to_owned()), ("dep/dep.h", dep_h.to_owned())];
    Program { files, library: None, ..library("") }
}

// A group that includes a system header says nothing of owned code, whether
// a command names its macro or not.
#[test]
fn a_skipped_include_of_a_system_header_stops_nothing_open_world() {
    header_only(TYPEINFO).full().published("system", OPEN, (8, 8));
    let flags: [&[&str]; 2] = [&["-DDEP_EXTRA=0"]; 2];
    let flagged = || Program { flags, ..header_only(TYPEINFO) };
    flagged().full().published("system-flag", OPEN, (8, 8));
}

#[test]
fn a_skipped_include_of_a_system_header_is_not_listed() {
    let flags: [&[&str]; 2] = [&["-DDEP_EXTRA=0"]; 2];
    Program { flags, ..header_only(TYPEINFO) }.published("system-flag", &[], (8, 8));
}

/// The groups that a unit test of a real project skips when the test
/// framework is a read-only dependency: where one is, its lines, the flag of
/// the commands, and a header that the program includes itself. All of them
/// include a file of the system or of the compiler.
const FRAMEWORK: [(&str, &str, &str, &str); 5] = [
    // The framework, built without run-time type information.
    ("rtti", "#if GTEST_HAS_RTTI\n#include <typeinfo>\n#endif\n", "-DGTEST_HAS_RTTI=0", "typeinfo"),
    // A header of the project itself, which the framework includes.
    ("ndebug", "#ifndef NDEBUG\n#include <string>\n#endif // NDEBUG\n", "-DNDEBUG", "string"),
    // The compiler's `stddef.h`, asked for one type and for all.
    (
        "stddef-one",
        "#include \"dep/stddef.h\"\n#include <stddef.h>\n",
        "-D__need_size_t",
        "stddef.h",
    ),
    ("stddef-all", "#include \"dep/stddef.h\"\n#include <cstddef>\n", "-D_GNU_SOURCE", "cstddef"),
    // The C library's `stdio.h`.
    (
        "stdio",
        "#include <stdio.h>\n#if defined __USE_XOPEN && !defined __USE_XOPEN2K && \
         !defined __USE_GNU\n# include <bits/getopt_posix.h>\n#endif\n",
        "-D_GNU_SOURCE",
        "cstdio",
    ),
];

/// The directives of the compiler's `stddef.h`.
const STDDEF_H: &str = "\
#if !defined(__need_ptrdiff_t) && !defined(__need_size_t)
#define __need_ptrdiff_t
#define __need_size_t
#include \"stddef_macro.h\"
#endif
#if defined(__need_ptrdiff_t)
#include \"stddef_ptrdiff.h\"
#undef __need_ptrdiff_t
#endif
#if defined(__need_size_t)
#include \"stddef_size.h\"
#undef __need_size_t
#endif
";

/// Runs the shape of [`FRAMEWORK`] named `name`.
fn framework(name: &str) {
    let (_, lines, flag, elsewhere) = FRAMEWORK.into_iter().find(|f| f.0 == name).unwrap();
    let flag = [flag];
    let program = |main: &str| {
        Program { flags: [&flag; 2], ..header_library(lines) }
            .with("code/m.cpp", main)
            .with("dep/stddef.h", STDDEF_H)
            .with("dep/stddef_macro.h", "")
            .with("dep/stddef_ptrdiff.h", "")
            .with("dep/stddef_size.h", "")
            .full()
    };
    program(TWICE).published(name, OPEN, (8, 8));
    let again = program(&format!("#include <{elsewhere}>\n{TWICE}"));
    if elsewhere == "string" {
        reads_string(&again, &format!("{name}-again"));
    } else {
        again.published(&format!("{name}-again"), OPEN, (8, 8));
    }
    let owned = "#pragma once\n#include \"own/lines.h\"\n\
                 namespace dep { inline int twice(int v) { return 2 * v; } }\n";
    program(TWICE)
        .with("dep/dep.h", owned)
        .with("code/own/lines.h", &format!("#pragma once\n{lines}"))
        .published(&format!("{name}-owned"), OPEN, (8, 8));
}

/// `program` includes `<string>`: published at C++17 with the reader
/// accepted. Since C++20 the front end does not say what some substitutions
/// in the standard library's concepts depend on, so the reader is not
/// accepted, whatever the library skips. No row is a skipped include's. In the
/// engine all that the reader has stays then, and nothing is left to publish.
fn reads_string(program: &Program<'_>, name: &str) {
    const UNACCOUNTED: &str = "unaccounted substitution/";
    program.every(name, OPEN, |what, did| {
        assert!(named(&did.summary).is_empty(), "{what}: {}", did.text);
        if what.contains(STANDARDS[0]) {
            did.is_published(what, (8, 8));
        } else if judged(what) {
            did.is_withheld(what, "base_verified", Some(UNACCOUNTED));
        } else {
            did.has_value(what, (8, 8));
            assert_eq!(did.unverified(), Some(1), "{what}: {}", did.text);
        }
    });
}

// None of these groups leaves a row on a reader: the change is published and
// every reader accepted, whether the framework or an owned header it includes
// holds the group, and whether the program includes the named header itself.
#[test]
fn a_test_framework_without_run_time_types_stops_nothing_open_world() {
    framework("rtti");
}

#[test]
fn a_skipped_include_of_string_in_a_release_build_stops_nothing_open_world() {
    framework("ndebug");
}

// The same end without any skipped group: what stops the reader of
// `<string>` since C++20 is not the include.
#[test]
fn a_reader_of_string_ends_the_same_without_a_skipped_include_open_world() {
    let main = format!("#include <string>\n{TWICE}");
    reads_string(&header_library("").with("code/m.cpp", &main), "string-alone");
}

#[test]
fn the_skipped_groups_of_the_compilers_stddef_h_stop_nothing_open_world() {
    framework("stddef-one");
    framework("stddef-all");
}

#[test]
fn the_skipped_groups_of_the_c_librarys_stdio_h_stop_nothing_open_world() {
    framework("stdio");
}

/// The library's own build is not in the run, with and without the macro on
/// an owned command.
fn skips_an_owned_header() -> Vec<Stopped> {
    let flags: [&[&str]; 3] = [&[], &["-DDEP_USES_OWN=0"], &["-UDEP_USES_OWN"]];
    let case = |flags: &'static [&'static str]| {
        let program = Program { flags: [flags; 2], ..library(NAMES_OWNED) };
        let program = if flags == ["-UDEP_USES_OWN"] { program } else { program.full() };
        let at = ("dep/dep.h", 3);
        ("owned".to_owned(), program, at, "\"own/own.h\"", "/code/own/own.h")
    };
    flags.map(case).into()
}

// The change is refused, and the row names the include.
#[test]
fn a_skipped_include_of_an_owned_header_stops_the_change_open_world() {
    all_refused(skips_an_owned_header());
}

// Two readers of the library's header: one row, and it counts both.
#[test]
fn a_skipped_include_that_refuses_two_readers_counts_both_open_world() {
    let own = "#include \"own/own.h\"\n#include \"dep/dep.h\"\n\
               int legacy::size(int v) { return v + 3; }\n";
    let program = library(NAMES_OWNED).with("code/own/own.cpp", own);
    program.every("two-readers", OPEN, |what, did| {
        assert!(did.after.is_none(), "{what}: {}", did.patch);
        let row = did.only(what, ("dep/dep.h", 3), "\"own/own.h\"", "/code/own/own.h");
        assert_eq!(get_u64(row, "observers"), Some(2), "{what}: {}", did.text);
        assert!(did.text.contains("/code/own/own.h in 2 observer(s) (first "), "{}", did.text);
        let said = did.summary.get("skipped_includes").unwrap();
        assert_eq!(get_u64(said, "refused_observers"), Some(2), "{what}");
    });
}

/// The owned header behind a macro.
const MACRO_OPERAND: &str =
    "#if DEP_USES_OWN\n#define DEP_OWN \"own/own.h\"\n#include DEP_OWN\n#endif\n";

/// The same with a macro operand.
fn skips_a_macro() -> Vec<Stopped> {
    let flags: [&[&str]; 2] = [&[], &["-DDEP_USES_OWN=0"]];
    let case = |flags: &'static [&'static str]| {
        let program = Program { flags: [flags; 2], ..library(MACRO_OPERAND) }.full();
        ("macro".to_owned(), program, ("dep/dep.h", 4), "DEP_OWN", "")
    };
    flags.map(case).into()
}

// The front end names no file for a macro operand, so it may be an owned
// one, and here it is: refused.
#[test]
fn a_skipped_include_of_a_macro_stops_the_change_open_world() {
    all_refused(skips_a_macro());
}

#[test]
fn a_skipped_include_of_an_owned_header_or_a_macro_is_published_and_listed() {
    all_listed(skips_an_owned_header());
    all_listed(skips_a_macro());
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
fn known_cost_a_harmless_skipped_include_of_a_macro_stops_a_right_change_open_world() {
    for flags in [&[][..], &["-DDEP_MORE=0"]] {
        harmless_macro(flags, false).refused("macro-harmless", ("dep/dep.h", 4), "DEP_STD", "");
    }
    harmless_macro(&[], true).refused("macro-listed", ("dep/dep.h", 4), "DEP_STD", "");
}

#[test]
fn a_harmless_skipped_include_of_a_macro_is_published_and_listed() {
    for (flags, listed) in [(&[][..], false), (&["-DDEP_MORE=0"], false), (&[], true)] {
        harmless_macro(flags, listed).every("macro-closed", &[], |what, did| {
            did.has_value(what, (8, 8));
            let row = did.only(what, ("dep/dep.h", 4), "DEP_STD", "");
            assert_eq!(get_str(row, "answer"), Some("closed world"), "{what}");
            did.rests_on_the_declaration(what, 1);
            // The library's build takes the include. A read-only file that
            // reads a macro operand leaves its reader unverified by itself
            // (`spec/verify.md` §2.1 (g)), and the row is carried.
            assert_eq!(did.unverified(), Some(u64::from(listed)), "{what}: {}", did.text);
        });
    }
}

// Known cost: glibc's `limits.h` skips `#include_next <limits.h>`, which no
// directory after its own answers. An owned file of that name stops a right
// change, since the system's directories are not exempt.
#[test]
fn known_cost_an_owned_limits_h_stops_a_reader_of_glibcs_open_world() {
    limits_h().every("limits", OPEN, |what, did| {
        assert!(did.after.is_none() && did.patch.is_empty(), "{what}: {}", did.patch);
        did.lists_limits_h(what, 1);
        // The text names the include, its place, the owned file and the way
        // out, and one line has the number of readers lost for it.
        for said in [
            "skipped include <limits.h> at /usr/include/limits.h:",
            "/code/own/limits.h in 1 observer(s)",
            "skipped include: 1 observer(s) refused for one \
             (verify.ownership.skipped_include_refused_observers)",
            "leave out `--open-world`: the closed world says that no other build exists",
        ] {
            assert!(did.text.contains(said), "{what}: {}", did.text);
        }
    });
}

#[test]
fn an_owned_limits_h_does_not_stop_a_reader_of_glibcs() {
    limits_h().every("limits-closed", &[], |what, did| {
        did.is_published(what, (8, 8));
        did.lists_limits_h(what, 0);
    });
}

/// A program with an owned `limits.h` whose reader reads glibc's.
fn limits_h() -> Program<'static> {
    let main = "#include <limits.h>\n#include \"own/own.h\"\n#include \"dep/dep.h\"\n\
                int main() { return dep::twice(legacy::size(1)); }\n";
    header_library("").with("code/m.cpp", main).with("code/own/limits.h", "").full()
}

impl Did {
    /// The one include listed is glibc's `<limits.h>`, and `refused` readers
    /// are lost for it.
    fn lists_limits_h(&self, what: &str, refused: u64) {
        let [row] = named(&self.summary) else { panic!("{what}: {}", self.text) };
        assert_eq!(get_str(row, "written"), Some("<limits.h>"), "{what}");
        assert_eq!(get_str(row, "file"), Some("/usr/include/limits.h"), "{what}");
        assert!(get_str(row, "target").unwrap().ends_with("/code/own/limits.h"), "{what}");
        let said = self.summary.get("skipped_includes").unwrap();
        assert_eq!(get_u64(said, "refused_observers"), Some(refused), "{what}");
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
        library(skipped).full().every("closed", &[], |what, did| {
            did.is_published(what, (7, 44));
            let row = did.only(what, ("dep/dep.h", line), written, target);
            assert_eq!(get_str(row, "answer"), Some("closed world"));
            assert_eq!(get_u64(row, "observers"), Some(1));
            assert!(did.text.contains("): closed world\n"), "{}", did.text);
            assert!(!did.text.contains("put it there first"), "{}", did.text);
        });
    }
}

// The declaration does not hold where the run leaves a compile of its database
// out: the include is judged, and the advice names that compile in place of
// the option that was given.
#[test]
fn a_closed_world_with_a_compile_left_out_does_not_hold() {
    let program = Program { unread: words(&["cl /c code/left.cpp"]), ..library(NAMES_OWNED) };
    let accept = ["--accept-unread", "code/left.cpp"];
    program.full().every("left-out-compile", &accept, |what, did| {
        assert!(did.after.is_none() && did.patch.is_empty(), "{what}: {}", did.patch);
        let row = did.only(what, ("dep/dep.h", 3), "\"own/own.h\"", "/code/own/own.h");
        assert_eq!(get_str(row, "answer"), Some("refused"), "{what}");
        let said = "does not hold: the command of code/left.cpp left out by the user's word \
                    (unsupported_compiler";
        assert_eq!(get_str(&did.summary, "world"), Some("open"), "{what}");
        assert!(did.summary.get("world_left_out").is_some(), "{what}");
        assert!(did.text.contains(said), "{what}: {}", did.text);
        assert!(!did.text.contains("put it there first"), "{what}: {}", did.text);
    });
}

// The library's build is in the database and the run does not select it. No
// one reads that build, so the closed world does not hold: the first program
// would change from 7 to 44. No option asks for that answer, and each text
// and report that gives one names the entry.
#[test]
fn a_command_of_the_database_that_the_run_does_not_select_is_an_unread_build() {
    for (skipped, line, written, target) in
        [(NAMES_OWNED, 3, "\"own/own.h\"", "/code/own/own.h"), (MACRO_OPERAND, 4, "DEP_OWN", "")]
    {
        let program = || Program { listed: true, ..library(skipped) };
        program().full().every("not-selected", &["--only", "/code/"], |what, did| {
            assert!(did.after.is_none() && did.patch.is_empty(), "{what}: {}", did.patch);
            // The judged modes publish nothing for a part of the database,
            // whatever its readers hold.
            if judged(what) {
                let engine = what.contains(ENGINE[0]);
                let stop = if engine { "incomplete_verification" } else { "verify_rejected" };
                assert_eq!(get_str(&did.summary, "stop_reason"), Some(stop), "{what}");
            } else {
                let row = did.only(what, ("dep/dep.h", line), written, target);
                assert_eq!(get_str(row, "answer"), Some("refused"), "{what}");
            }
            let why = "1 of 3 command(s) of the database not selected, the first ";
            let world = did.text.lines().find(|l| l.starts_with("world: ")).unwrap();
            assert!(world.starts_with(&format!("world: open; {why}")), "{what}: {world}");
            assert!(world.ends_with("/dep/dep.cpp"), "{what}: {world}");
            assert_eq!(get_str(&did.summary, "world"), Some("open"), "{what}");
            let said = did.summary.get("world_not_selected").unwrap();
            assert_eq!((get_u64(said, "count"), get_u64(said, "of")), (Some(1), Some(3)));
            assert!(get_str(said, "first").unwrap().ends_with("/dep/dep.cpp"), "{what}");
            let advice = format!("the closed world does not hold: {why}");
            assert!(judged(what) || did.text.contains(&advice), "{what}: {}", did.text);
            assert!(!did.text.contains("--open-world"), "{what}: {}", did.text);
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
            held("held-open", OPEN, false);
            held("held-closed", &[], dep_h.is_empty());
        }
        let left_out = two_configurations(skipped, calls, calling);
        left_out.every("left-out", &[], |what, did| {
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
// macro not verified (`spec/verify.md` §2.1 (g)); it is compared all the
// same. The judged modes accept no such reader and withhold the change.
#[test]
fn a_right_change_is_published_for_both_configurations_in_the_run() {
    let more = "#if DEP_USES_OWN\n#include \"more.h\"\n#endif\n";
    let runs: [(&str, &[&str], u64); 3] =
        [(more, OPEN, 0), (more, &[], 0), (MORE_OF_MACRO, &[], 1)];
    for (skipped, options, unverified) in runs {
        both_listed(skipped).every("held-right", options, |what, did| {
            if unverified > 0 && judged(what) {
                did.is_withheld(what, "base_verified", None);
                assert!(did.before.iter().all(|&v| v == 3), "{what}: {:?}", did.before);
                assert!(did.other_before.iter().all(|&v| v == 4), "{what}");
                if what.contains(ENGINE[0]) {
                    // All that the reader reads stays, so the image is the source.
                    let kept = stays(&did.summary);
                    let [(units, "inputs", _)] = &kept[..] else { panic!("{what}: {kept:?}") };
                    assert_eq!(units, &["legacy::size(int)"], "{what}");
                }
                return;
            }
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
    let ladders = ["--site-ladders", "--judge-rounds", "20"];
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
    for options in [OPEN, &[]] {
        let program = Program { listed: true, ..library(NAMES_OWNED) };
        program.every("listed", options, |what, did| {
            assert!(did.after.is_none(), "{what}: {}", did.patch);
            assert_eq!(did.patch, "", "{what}");
        });
    }
}

/// Whatever skips the group, and however the owned header is written: each
/// include here is a row of its own.
const EVERY_FORM: &str = "\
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

#[test]
fn an_owned_header_is_named_through_every_form_of_group_and_operand_open_world() {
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
    header_library(EVERY_FORM).every("forms", OPEN, |what, did| {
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

#[test]
fn an_owned_header_is_listed_through_every_form_of_group_and_operand() {
    header_library(EVERY_FORM).listed("forms", 8);
}

/// [`library`] whose call is inline in the header, with no source.
fn header_library(skipped: &str) -> Program<'static> {
    header_only(&format!(
        "#pragma once\n{skipped}namespace dep {{ inline int twice(int v) {{ return 2 * v; }} }}\n"
    ))
}

/// The owned header behind a symbolic link in the library, and behind a
/// second read-only header that every reader enters.
fn skips_through_another_header() -> Vec<Stopped> {
    let link = library("#if DEP_USES_OWN\n#include \"alias.h\"\n#endif\n")
        .with("dep/alias.h", "-> ../code/own/own.h");
    let more = "#pragma once\n#if DEP_USES_OWN\n#include \"own/own.h\"\n#endif\n";
    let second = library("#include \"more.h\"\n").with("dep/more.h", more);
    let own = "/code/own/own.h";
    vec![
        ("link".to_owned(), link, ("dep/dep.h", 3), "\"alias.h\"", "own.h"),
        ("second".to_owned(), second, ("dep/more.h", 3), "\"own/own.h\"", own),
    ]
}

#[test]
fn an_owned_header_is_named_through_a_link_and_a_second_header_open_world() {
    all_refused(skips_through_another_header());
}

#[test]
fn an_owned_header_is_listed_through_a_link_and_a_second_header() {
    all_listed(skips_through_another_header());
}

/// A library that skips a header the build makes.
fn skips_a_made_header() -> Program<'static> {
    let gen_only = "#if DEP_USES_GEN\n#include \"gen/api.h\"\n#endif\n";
    Program { rebuilt: &["gen/api.h"], ..header_library(gen_only) }
        .with("gen/api.h", "#include \"own/own.h\"\n")
}

/// One that skips it and the owned header in one group.
fn skips_a_made_and_an_owned_header() -> Program<'static> {
    let skipped = "#if DEP_USES_OWN\n#include \"gen/api.h\"\n#include \"own/own.h\"\n#endif\n";
    Program { rebuilt: &["gen/api.h"], ..library(skipped) }.with("gen/api.h", "")
}

// Of two in one group each is named.
#[test]
fn a_rebuilt_header_counts_as_owned_open_world() {
    let at = ("dep/dep.h", 3);
    skips_a_made_header().refused("rebuilt", at, "\"gen/api.h\"", "/gen/api.h");
    skips_a_made_and_an_owned_header().every("rebuilt-both", OPEN, |what, did| {
        assert!(did.after.is_none(), "{what}: {}", did.patch);
        assert_eq!(named(&did.summary).len(), 2, "{what}: {}", did.text);
    });
}

#[test]
fn a_rebuilt_header_is_listed_as_an_owned_one() {
    skips_a_made_header().listed("rebuilt", 1);
    skips_a_made_and_an_owned_header().listed("rebuilt-both", 2);
}

/// A program whose library embeds the owned header's text where its own build
/// sets the macro: 51 bytes, 49 once the namespace has its new name.
fn embeds(operand: &str) -> Program<'static> {
    let dep_h = format!(
        "#pragma once\ninline int bytes() {{\n#if DEP_USES_OWN\n\
         static const unsigned char all[] = {{\n#embed {operand}\n}};\nreturn sizeof(all);\n\
         #else\nreturn 1;\n#endif\n}}\nnamespace dep {{ int call(); }}\n"
    );
    Program { clang_only: true, ..library("") }
        .with("dep/dep.h", &dep_h)
        .with("dep/dep.cpp", "#include \"dep/dep.h\"\nint dep::call() { return bytes(); }\n")
}

const EMBED_FORMS: [(&str, &str, &str, &[&str]); 3] = [
    ("path", "\"../code/own/own.h\"", "/code/own/own.h", FLAG_ON),
    ("name", "<own.h>", "/code/own/own.h", &["-DDEP_USES_OWN=1", "--embed-dir=@/code/own"]),
    (
        "macro",
        "DEP_FILE",
        "",
        &["-DDEP_USES_OWN=1", "-DDEP_FILE=<own/own.h>", "--embed-dir=@/code"],
    ),
];

/// [`embeds`] with one of [`EMBED_FORMS`] and the flags of the owned commands.
fn skipped_embed(
    (name, operand, _, library): (&str, &str, &str, &'static [&'static str]),
    flags: &'static [&'static str],
) -> Program<'static> {
    let full = name == "path";
    Program { library: Some(library), flags: [flags; 2], full, ..embeds(operand) }
}

// The bytes of an owned file are what the change rewrites, so an `#embed` in
// a skipped group is judged as an `#include`: found, by its name, and with a
// macro operand.
#[test]
fn a_skipped_embed_of_an_owned_file_is_judged_as_an_include_open_world() {
    let at = ("dep/dep.h", 5);
    for form in EMBED_FORMS {
        let (name, operand, target, _) = form;
        let called = format!("embed-{name}");
        skipped_embed(form, &[]).refused(&called, at, operand, target);
        if name == "path" {
            skipped_embed(form, &["-DDEP_USES_OWN=0"]).refused(&called, at, operand, target);
        }
    }
    // The library's own data is no owned file; it is listed as not read.
    embeds("\"data.bin\"").with("dep/data.bin", "1234").every("embed-data", OPEN, |what, did| {
        did.is_published(what, (7, 7));
        assert_eq!(did.unread(), ["data.bin"], "{what}");
    });
}

#[test]
fn a_skipped_embed_of_an_owned_file_is_published_and_listed() {
    for form in EMBED_FORMS {
        let (name, operand, target, _) = form;
        let called = format!("embed-{name}");
        skipped_embed(form, &[]).every(&called, &[], |what, did| {
            did.is_published(what, (54, 52));
            let row = did.only(what, ("dep/dep.h", 5), operand, target);
            assert_eq!(get_str(row, "directive"), Some("embed"), "{what}");
            assert_eq!(get_str(row, "answer"), Some("closed world"), "{what}");
        });
        if name == "path" {
            skipped_embed(form, &["-DDEP_USES_OWN=0"]).listed(&called, 1);
        }
    }
}

/// The project's hook that a library includes for its configuration.
const HOOK: &str = "#pragma once\n#if HOOK_MORE\n#include \"own/own.h\"\n#endif\n";

/// [`library`] that includes the project's `code/own/hook.h`, or its
/// `outer.h`, which includes the hook; its own build sets the hook's macro.
fn hooked(header: &str) -> Program<'static> {
    Program {
        library: Some(&["-DHOOK_MORE=1"]),
        ..library(&format!("#include \"own/{header}\"\n"))
    }
    .with("code/own/hook.h", HOOK)
    .with("code/own/outer.h", "#pragma once\n#include \"own/hook.h\"\n")
}

/// [`hooked`], where a reader's own code includes no hook before the library.
fn hooked_first_by_the_library() -> Vec<Stopped> {
    let off: [&[&str]; 2] = [&["-DHOOK_MORE=0"]; 2];
    [
        ("hook", hooked("hook.h").full()),
        ("hook-off", Program { flags: off, ..hooked("hook.h") }),
        ("hook-nested", hooked("outer.h")),
    ]
    .map(|(name, program)| (name.to_owned(), program, HOOKED_AT, "\"own/own.h\"", HOOKED))
    .into()
}

/// [`hooked`], where owned code includes the hook, or the header that includes
/// it, before the library does.
fn hooked_first_by_owned_code() -> Vec<Stopped> {
    [
        ("hook-first", "hook.h", "hook.h"),
        ("hook-nested-first", "outer.h", "outer.h"),
        ("hook-inner-first", "outer.h", "hook.h"),
    ]
    .map(|(name, header, first)| {
        let program = hooked(header).with("code/m.cpp", &hook_before_main(first)).full();
        (name.to_owned(), program, HOOKED_AT, "\"own/own.h\"", HOOKED)
    })
    .into()
}

fn hook_before_main(header: &str) -> String {
    format!("#include \"own/{header}\"\n{MAIN}")
}

const HOOKED_AT: (&str, u64) = ("own/hook.h", 3);
const HOOKED: &str = "/code/own/own.h";

// A library that includes a hook of the project compiles it with its own
// flags, which may enter a group that every command of the run skips. So a
// hook is judged where the library includes it, also when owned code read it
// first and the library's inclusion is skipped, and not where owned code
// alone includes it.
#[test]
fn a_projects_config_hook_that_a_library_includes_is_judged_open_world() {
    all_refused(hooked_first_by_the_library());
    all_refused(hooked_first_by_owned_code());
    // Only owned code includes it: the commands of the run say how.
    hooked("hook.h")
        .with("dep/dep.h", "#pragma once\nnamespace dep { int call(); }\n")
        .with("dep/dep.cpp", "#include \"dep/dep.h\"\nint dep::call() { return 5; }\n")
        .with("code/m.cpp", &hook_before_main("hook.h"))
        .published("hook-owned-alone", OPEN, (8, 8));
}

// The library's own build is not in the database, so it is declared absent:
// what it computes may change, and the include is listed.
#[test]
fn a_projects_config_hook_that_a_library_includes_is_published_and_listed() {
    for (name, program, at, written, target) in hooked_first_by_the_library() {
        program.every(&name, &[], |what, did| {
            did.is_published(what, (7, 44));
            let row = did.only(what, at, written, target);
            assert_eq!(get_str(row, "answer"), Some("closed world"), "{what}");
        });
    }
}

// Owned code read the hook first, so the library's `#include` of it is
// skipped, and the group in it counts by another cause, which the closed world
// does not lift: the judged modes withhold the change. The ordinary mode
// publishes it with that reader not verified. The library's own build is not
// in the database, so the 44 is of a build declared absent, and the include is
// listed.
#[test]
fn a_config_hook_that_owned_code_reads_first_withholds_in_the_closed_world_too() {
    for (name, program, at, written, target) in hooked_first_by_owned_code() {
        program.every(&name, &[], |what, did| {
            assert!(did.text.contains("\nworld: closed\n"), "{what}: {}", did.text);
            let row = did.only(what, at, written, target);
            assert_eq!(get_str(row, "answer"), Some("closed world"), "{what}");
            if judged(what) {
                did.is_withheld(
                    what,
                    "base_verified",
                    Some("ownership/skipped-group-in-tainted-file"),
                );
            } else {
                did.has_value(what, (7, 44));
                assert_eq!(did.unverified(), Some(1), "{what}: {}", did.text);
            }
        });
    }
}

/// A hook that the build makes.
fn made_hook() -> Program<'static> {
    Program { rebuilt: &["gen"], ..hooked("hook.h") }
        .with("dep/dep.h", "#pragma once\n#include \"gen/hook.h\"\nnamespace dep { int call(); }\n")
        .with("gen/hook.h", HOOK)
}

/// A library that includes the hook, and skips a second include of it.
fn skipped_hook() -> Program<'static> {
    let twice = "#include \"own/hook.h\"\n#if 0\n#include \"own/hook.h\"\n#endif\n";
    header_library(twice).with("code/own/hook.h", HOOK)
}

#[test]
fn a_made_hook_and_a_skipped_hook_are_listed() {
    made_hook().listed("hook-made", 1);
    skipped_hook().listed("hook-twice", 2);
}

// A hook that the build makes is judged in the same way, and a skipped
// include of the hook itself is a row beside the one in it.
#[test]
fn a_made_hook_and_a_skipped_hook_are_judged_open_world() {
    made_hook().refused("hook-made", ("gen/hook.h", 3), "\"own/own.h\"", "/code/own/own.h");
    skipped_hook().every("hook-twice", OPEN, |what, did| {
        assert!(did.after.is_none(), "{what}: {}", did.patch);
        let said = |row| (get_str(row, "written").unwrap(), get_u64(row, "line").unwrap());
        let rows: Vec<_> = named(&did.summary).iter().map(said).collect();
        assert_eq!(rows, [("\"own/own.h\"", 3), ("\"own/hook.h\"", 4)], "{what}");
    });
}

/// [`library`] with its header at `header` in the run's system root `sys/`,
/// where the driver finds it by itself. The library's own build has the
/// project's `code/own` on its search path, which no command of the run has.
fn installed(header: &'static str, skipped: &str) -> Program<'static> {
    const ROOT: &str = "--sysroot=@/sys";
    let angled = |text: &str| text.replace("\"dep/dep.h\"", "<dep.h>");
    let program = Program {
        flags: [&[ROOT]; 2],
        library: Some(&[ROOT, "-DDEP_USES_OWN=1", "-I@/code/own"]),
        ..library("")
    };
    program
        .with(header, &format!("#pragma once\n{skipped}namespace dep {{ int call(); }}\n"))
        .with("code/m.cpp", &angled(MAIN))
        .with("dep/dep.cpp", &angled(DEP_CPP))
}

const INSTALLED: [&str; 2] = ["sys/usr/include/dep.h", "sys/usr/local/include/dep.h"];

const NAMES_BY_NAME: &str = "#if DEP_USES_OWN\n#include \"own.h\"\n#endif\n";

// Any package installs into the system's own include directories. What such
// a header asks for and is not there is judged by its name, as in a header
// the command line leads to.
#[test]
fn a_header_installed_in_a_system_directory_is_judged_by_the_name_it_asks_for_open_world() {
    for header in INSTALLED {
        let name = header.replace('/', "-");
        let program = installed(header, NAMES_BY_NAME).full();
        program.refused(&name, (header, 3), "\"own.h\"", "/code/own/own.h");
        // No owned file has the name.
        let other = "#if DEP_EXTRA\n#include \"other.h\"\n#endif\n";
        installed(header, other).published(&name, OPEN, (44, 44));
    }
}

#[test]
fn a_header_installed_in_a_system_directory_is_listed_by_the_name_it_asks_for() {
    for header in INSTALLED {
        installed(header, NAMES_BY_NAME).every(&header.replace('/', "-"), &[], |what, did| {
            did.is_published(what, (7, 44));
            let row = did.only(what, (header, 3), "\"own.h\"", "own.h");
            assert_eq!(row.get("found"), Some(&Value::Bool(false)), "{what}");
            assert_eq!(get_str(row, "answer"), Some("closed world"), "{what}");
        });
    }
}

/// A directory of the C++ library in the test's system root.
const CXX_DEP: &str = "sys/usr/include/c++/14/dep.h";
const SEES_CXX: &str = "@/sys/usr/include/c++/14";

/// [`installed`] with the header in the C++ library's own directory of a GCC
/// installation, which the front end's search list marks as such. The
/// compilers that take the values get the directory by name.
fn in_the_cxx_library(skipped: &str) -> Program<'static> {
    const RUN: &[&str] = &["--target=x86_64-linux-gnu", "--sysroot=@/sys"];
    Program {
        flags: [RUN; 2],
        compiled: Some(&["-idirafter", SEES_CXX]),
        library: Some(&["-idirafter", SEES_CXX, "-DDEP_USES_OWN=1", "-I@/code/own"]),
        ..installed(CXX_DEP, skipped)
    }
    .with("sys/usr/lib/gcc/x86_64-linux-gnu/14/crtbegin.o", "")
}

/// What such a header reaches: an owned file, a macro, and one of a header
/// elsewhere that it names by an absolute path.
fn reached_in_the_cxx_library() -> Vec<Stopped> {
    let own = "/code/own/own.h";
    let absolute = in_the_cxx_library("#include \"@/real/real.h\"\n")
        .with("real/real.h", &format!("#pragma once\n{NAMES_BY_NAME}"));
    let (found, by_macro) = (in_the_cxx_library(NAMES_OWNED), in_the_cxx_library(MACRO_OPERAND));
    vec![
        ("cxx-found".to_owned(), found, (CXX_DEP, 3), "\"own/own.h\"", own),
        ("cxx-macro".to_owned(), by_macro, (CXX_DEP, 4), "DEP_OWN", ""),
        ("cxx-absolute".to_owned(), absolute, ("real/real.h", 3), "\"own.h\"", own),
    ]
}

// Such a header is exempt only from the rule on a name that is not found. An
// include that leads to an owned file, and one of a macro, stop the change
// there too, and so does one of a header elsewhere.
#[test]
fn a_header_in_the_cxx_librarys_directory_is_judged_by_what_it_reaches_open_world() {
    all_refused(reached_in_the_cxx_library());
}

#[test]
fn what_a_header_in_the_cxx_librarys_directory_reaches_is_listed() {
    all_listed(reached_in_the_cxx_library());
}

/// A dependency that keeps the old root and skips a system header.
const KEEPS_THE_ROOT: &str = r"#ifndef DEP_D_H
#define DEP_D_H
#if DEP_HAS_RTTI
#include <typeinfo>
#endif
namespace legacy { inline int base(int v) { return v + 1; } }
#endif
";
const CALLS_BOTH_ROOTS: [(&str, &str); 2] = [
    (
        "code/a.h",
        r"#ifndef OWN_A_H
#define OWN_A_H
namespace legacy { struct Info { int v; }; inline int get(const Info &i) { return i.v; } }
#endif
",
    ),
    (
        "code/m.cpp",
        r#"#include "dep/d.h"
#include "a.h"
int main() { return legacy::get(legacy::Info{3}) + legacy::base(1); }
"#,
    ),
];

/// The same, where a printing helper of a second dependency tries the
/// dependency's operator for the owned class.
const TRIES_THE_ROOT: [(&str, &str); 4] = [
    (
        "dep/d.h",
        r"#ifndef DEP_D_H
#define DEP_D_H
#include <type_traits>
#include <utility>
namespace legacy {
struct raw_stream { int n = 0; };
inline raw_stream &operator<<(raw_stream &s, int v) { s.n += v; return s; }
template <typename S, typename T>
std::enable_if_t<!std::is_reference_v<S> && std::is_base_of_v<raw_stream, S>, S &&> operator<<(S &&s, const T &v) {
  s << v;
  return std::move(s);
}
}
#endif
",
    ),
    (
        "dep/kit.h",
        r"#pragma once
#include <utility>
#if M
#include <typeinfo>
#endif
namespace kit {
struct sink { int n = 0; };
struct blocker {};
void operator<<(blocker, blocker);
template <class T, class E = void> struct stream_switch {
  static const T &printable(const T &v) { return v; }
};
template <class T> decltype(auto) printable(const T &v) { return stream_switch<T>::printable(v); }
struct stream_printer {
  template <class T> static auto print(const T &v, sink *s) -> decltype((void)(*s << kit::printable(v))) { *s << kit::printable(v); }
};
struct fallback_printer {
  template <class T> static void print(const T &, sink *s) { s->n += 40; }
};
template <class T, class E, class P, class... Ps> struct find_first : find_first<T, E, Ps...> {};
template <class T, class P, class... Ps>
struct find_first<T, decltype(P::print(std::declval<const T &>(), nullptr)), P, Ps...> { using type = P; };
template <class T> int show(const T &v) {
  sink s;
  find_first<T, void, stream_printer, fallback_printer>::type::print(v, &s);
  return s.n;
}
}
",
    ),
    (
        "code/a.h",
        r"#pragma once
namespace legacy {
struct Info {
  int v;
};
}
",
    ),
    (
        "code/m.cpp",
        r#"#include "dep/d.h"
#include "dep/kit.h"
#include "a.h"
int main() { return kit::show(legacy::Info{3}); }
"#,
    ),
];

/// A program without a source of the library, every unit with `flag`.
fn under_flag(files: &[(&'static str, &str)], flag: &'static [&'static str]) -> Program<'static> {
    let program = Program { library: None, flags: [flag; 2], ..library("") };
    files.iter().fold(program, |p, (path, text)| p.with(path, text)).full()
}

// The skipped system header is no cause: the change is published.
#[test]
fn a_dependency_that_keeps_the_root_and_skips_a_system_header_stops_nothing_open_world() {
    let files = [&[("dep/d.h", KEEPS_THE_ROOT)], &CALLS_BOTH_ROOTS[..]].concat();
    under_flag(&files, &["-DDEP_HAS_RTTI=0"]).published("keeps-root", OPEN, (5, 5));
}

// Two causes in one reader. The skipped include is gone, and the other stays:
// the attempt that finds the dependency's operator before the move and not
// after it is not accounted for, and two of its substitutions are gone. The
// changed rows refuse the reader in every mode (WP-609), though the change is
// right: every mode leaves `Info` where it is and moves the rest, which the
// reader does not read. In the engine that is a stay (WP-636).
#[test]
fn a_skipped_include_that_stops_nothing_leaves_the_readers_other_cause_open_world() {
    let program = Program { old_gcc: true, ..under_flag(&TRIES_THE_ROOT, &["-DM=0"]) };
    program.every("two-causes", OPEN, |what, did| {
        assert!(named(&did.summary).is_empty(), "{what}: {}", did.text);
        if !what.contains(ENGINE[0]) {
            did.is_published(what, (40, 40));
            let changed = did.summary.get("changed_files").and_then(Value::as_array).unwrap();
            let own = |file: &Value| matches!(file, Value::Str(f) if f.contains("/code/own/own."));
            assert!(changed.len() == 2 && changed.iter().all(own), "{what}: {changed:?}");
            let frozen = did.summary.get("frozen_observers").and_then(Value::as_array).unwrap();
            let [reader] = frozen else { panic!("{what}: {frozen:?}") };
            assert!(get_str(reader, "main_path").unwrap().ends_with("/code/m.cpp"), "{what}");
            assert_eq!(get_str(reader, "cause"), Some("verify_rejected"), "{what}");
            let [stays] = reader.get("pins").and_then(Value::as_array).unwrap() else {
                panic!("{what}: {reader:?}")
            };
            // Site ladders write the name without its namespace.
            let name = get_str(stays, "name").unwrap();
            assert_eq!(name.rsplit("::").next(), Some("Info"), "{what}: {name}");
            return;
        }
        did.is_published(what, (40, 40));
        let kept = stays(&did.summary);
        // The rows are in the dependency's headers and `m.cpp` has no mover, so
        // what stays is all that `m.cpp` reads.
        let [(units, "inputs", _)] = &kept[..] else { panic!("{what}: {kept:?}") };
        assert_eq!(units, &["legacy::Info"], "{what}");
        assert!(!did.patch.contains("code/a.h"), "{what}: {}", did.patch);
        // The rows of the reader in the judgment that the stay answers.
        let first = control(&did.summary).get("stays").and_then(Value::as_array).unwrap()[0]
            .get("unpublished")
            .and_then(|u| u.get("readers")?.as_array())
            .unwrap();
        let [reader] = first else { panic!("{what}: {first:?}") };
        let rows = reader.get("rows").and_then(Value::as_array).unwrap().iter();
        // Not verify alone: the gate refuses the reader for its changed rows.
        let mut rows: Vec<_> = rows
            .map(|row| {
                assert_eq!(get_str(row, "reason"), Some("finding"), "{what}");
                let row = row.get("evidence").unwrap();
                let said = row.get("post").and_then(|p| get_str(p, "what")).unwrap();
                let file = get_str(row, "file").unwrap().rsplit('/').next().unwrap();
                (get_str(row, "kind").unwrap(), file, said)
            })
            .collect();
        rows.sort_unstable();
        rows.dedup();
        let left = [
            ("DerivedChanged", "d.h", ""),
            ("DerivedChanged", "type_traits", ""),
            ("DerivedIndeterminate", "kit.h", "unaccounted substitution/unaccounted"),
        ];
        assert_eq!(rows, left, "{what}");
    });
}

/// The program with two causes, where the library skips an owned header.
fn skips_an_owned_header_too() -> Program<'static> {
    let kit = TRIES_THE_ROOT
        .map(|(file, text)| (file, text.replace("#include <typeinfo>", "#include \"own/own.h\"")));
    assert_ne!(kit[1].1, TRIES_THE_ROOT[1].1);
    under_flag(&kit.each_ref().map(|(file, text)| (*file, text.as_str())), &["-DM=0"])
}

// What a skipped include of owned code withholds is published in no mode, also
// where the engine lets units stay and what is left would be accepted (WP-636).
// - The program above, whose library now skips an owned header. The stay cures
//   its other cause, as it does there, and the include still stops the change.
// - A header that a macro names.
// - A library's optional part, read by one file. That file's mover stays. The
//   movers of the other files, which do not read the library, are not published
//   either: a skipped include refuses the run and not a file.
#[test]
fn a_change_that_a_skipped_include_withholds_is_published_in_no_mode_open_world() {
    let own = "#include \"dep/dep.h\"\n\
               namespace legacy { static int q() { return lib(); } }\n\
               int t() { return legacy::q(); }\n";
    for (name, program, value) in [
        ("both-causes", skips_an_owned_header_too(), 40),
        ("macro", library(MACRO_OPERAND).full(), 7),
        ("one-reader", optional_part(own), 15),
    ] {
        program.every(&format!("withheld-{name}"), OPEN, |what, did| {
            did.publishes_nothing(what);
            assert!(did.before.iter().all(|&v| v == value), "{what}: {:?}", did.before);
            assert_eq!(named(&did.summary).len(), 1, "{what}: {}", did.text);
            assert_eq!(get_str(&named(&did.summary)[0], "answer"), Some("refused"), "{what}");
            let stop = get_str(&did.summary, "stop_reason");
            if what.contains(ENGINE[0]) {
                assert!(!stays(&did.summary).is_empty(), "{what}: {}", did.text);
                assert_eq!(stop, Some("gate_rejected"), "{what}");
            } else {
                assert_eq!(stop, Some("unattributed_ownership"), "{what}");
            }
        });
    }
}

// By default the first of these is published. The image that the engine folds
// again, where `Info` stays, is judged in the closed world as the first one is:
// the include is listed and stops nothing.
#[test]
fn a_stay_is_judged_in_the_closed_world_too() {
    skips_an_owned_header_too().every("closed-both-causes", &[], |what, did| {
        did.is_published(what, (40, 40));
        assert!(did.text.contains("\nworld: closed\n"), "{what}: {}", did.text);
        let [row] = named(&did.summary) else { panic!("{what}: {}", did.text) };
        assert_eq!(get_str(row, "answer"), Some("closed world"), "{what}");
        if what.contains(ENGINE[0]) {
            let kept = stays(&did.summary);
            let [(units, "inputs", _)] = &kept[..] else { panic!("{what}: {kept:?}") };
            assert_eq!(units, &["legacy::Info"], "{what}");
        }
    });
}

// Known limit (`spec/landed/verify/WP-242.md` §6): the name is not found, and
// the header is taken for one of the C++ library's. Published, wrong.
#[test]
fn known_wrong_a_header_put_into_the_cxx_librarys_directory_asks_by_name_open_world() {
    in_the_cxx_library(NAMES_BY_NAME).full().published("cxx-name", OPEN, (7, 44));
}

// Known limit (`spec/landed/verify/WP-242.md` §6): the library's build has a
// directory `dep/alt` with a link to the owned header, or to its directory. No
// command of the run finds the name, and no owned file ends with it.
// Published, wrong.
#[test]
fn known_wrong_a_link_that_only_the_librarys_build_finds_is_not_named_open_world() {
    for (name, header, link, to) in [
        ("link-file", "alias.h", "dep/alt/alias.h", "-> ../../code/own/own.h"),
        ("link-directory", "api/own.h", "dep/alt/api", "-> ../../code/own"),
    ] {
        let program =
            library(&format!("#if DEP_USES_OWN\n#include \"{header}\"\n#endif\n")).with(link, to);
        Program { library: Some(&["-DDEP_USES_OWN=1", "-I@/dep/alt"]), ..program }
            .full()
            .published(name, OPEN, (7, 44));
    }
}

// Known limit (`spec/landed/verify/WP-242.md` §6): the run finds a file of the
// library for the name, and the library's build, which has other directories,
// the owned one. Published, wrong, with the library's file named in the summary.
#[test]
fn known_wrong_another_file_that_the_librarys_build_finds_is_not_named_open_world() {
    let program = library(NAMES_BY_NAME).with("dep/none/own.h", "#pragma once\n");
    Program {
        flags: [&["-I@/dep/none"]; 2],
        library: Some(&["-DDEP_USES_OWN=1", "-I@/code/own"]),
        ..program
    }
    .full()
    .every("other-path", OPEN, |what, did| {
        did.is_published(what, (7, 44));
        assert!(named(&did.summary).is_empty(), "{what}: {}", did.text);
        assert_eq!(did.unread(), ["own.h"], "{what}");
    });
}

// A name no command finds: a row only when an owned file ends with it, by
// whole path components. The second is known noise: no build of this library
// reads the owned `config.h`, and the run cannot know it.
#[test]
fn a_header_that_is_not_found_counts_by_the_owned_files_of_its_name_open_world() {
    header_library(SKIPS_CONFIG_H).published("missing", OPEN, (8, 8));
    header_library(SKIPS_CONFIG_H)
        .with("code/own/myconfig.h", "")
        .with("code/own/config.hpp", "")
        .published("missing-other", OPEN, (8, 8));
    let owned = header_library(SKIPS_CONFIG_H).with("code/own/config.h", "");
    owned.every("missing-owned", OPEN, |what, did| {
        assert!(did.after.is_none(), "{what}: {}", did.patch);
        let row = did.only(what, ("dep/dep.h", 3), "\"config.h\"", "/code/own/config.h");
        assert_eq!(row.get("found"), Some(&Value::Bool(false)), "{what}");
        assert!(did.text.contains(" is not found and may name owned "), "{}", did.text);
    });
}

const SKIPS_CONFIG_H: &str = "#ifdef HAVE_CONFIG_H\n#include \"config.h\"\n#endif\n";

#[test]
fn a_header_that_is_not_found_is_listed_by_the_owned_file_of_its_name() {
    header_library(SKIPS_CONFIG_H).with("code/own/config.h", "").listed("missing-owned", 1);
}

// The C++ library's own headers skip such names too: `<config.h>` in
// libstdc++'s `gthr-default.h`, which this header reads. It asks for a file
// of the compiler's build, not for the owned one.
#[test]
fn a_header_of_the_cxx_library_does_not_ask_for_an_owned_file() {
    let main = "#include <ext/atomicity.h>\n#include \"own/own.h\"\n#include \"dep/dep.h\"\n\
                int main() { return dep::twice(legacy::size(1)); }\n";
    header_library("").with("code/m.cpp", main).with("code/own/config.h", "").published(
        "toolchain",
        &[],
        (8, 8),
    );
}

/// A command that takes the group reads the owned header itself.
fn one_reader_takes_it() -> Program<'static> {
    let skipped = "#if DEP_USES_OWN\n#include \"own/hook.h\"\n#endif\n";
    Program { flags: [&["-DDEP_USES_OWN=1"], &[]], ..header_library(skipped) }
        .with("code/own/hook.h", "#pragma once\n#define OWN_HOOK 1\n")
}

/// The same with a second reader, which skips it.
fn one_reader_takes_it_and_one_does_not() -> Program<'static> {
    let own = "#include \"own/own.h\"\n#include \"dep/dep.h\"\n\
               int legacy::size(int v) { return v + 3; }\n";
    one_reader_takes_it().with("code/own/own.cpp", own)
}

#[test]
fn a_reader_that_skips_what_another_takes_is_listed() {
    one_reader_takes_it_and_one_does_not().listed("disagree", 1);
}

// No row for the reader that takes it; the second reader is refused.
#[test]
fn a_reader_that_takes_the_include_has_no_row_open_world() {
    one_reader_takes_it().published("taken", OPEN, (8, 8));
    one_reader_takes_it_and_one_does_not().every("disagree", OPEN, |what, did| {
        assert!(did.after.is_none(), "{what}: {}", did.patch);
        let row = did.only(what, ("dep/dep.h", 3), "\"own/hook.h\"", "/code/own/hook.h");
        assert_eq!(get_u64(row, "observers"), Some(1), "{what}");
        assert!(get_str(row, "first").unwrap().ends_with("/code/own/own.cpp"), "{what}");
    });
}

// These operands name no file in any build, and the front end's record tells
// them from a macro: malformed, and they stop nothing. Another operand of that
// kind does name one:
// `known_wrong_a_header_name_that_a_macro_closes_is_not_judged_open_world`.
#[test]
fn a_malformed_operand_stops_nothing_open_world() {
    let flags: [&[&str]; 2] = [&["-DDEP_EXTRA=0"]; 2];
    for (name, operand) in [("empty", ""), ("open", " \"own/own.h"), ("paren", " (DEP_OWN)")] {
        let skipped = format!("#if DEP_EXTRA\n#include{operand}\n#endif\n");
        Program { flags, ..header_library(&skipped) }.every(name, OPEN, |what, did| {
            did.is_published(what, (8, 8));
            assert_eq!(did.summary.get("skipped_includes"), None, "{what}");
        });
    }
}

/// With no `>` on the line, a build that enters the group expands `GT` and
/// reads the owned header. The front end records the operand as malformed.
const MACRO_CLOSES: &str = "#define GT own/own.h>\n#if DEP_USES_OWN\n#include <GT\n#endif\n";

// Known limit (`spec/landed/verify/WP-242.md` §6): published, wrong, and not
// listed in the summary.
#[test]
fn known_wrong_a_header_name_that_a_macro_closes_is_not_judged_open_world() {
    for flags in [&[][..], &["-DDEP_USES_OWN=0"]] {
        let program = Program { flags: [flags; 2], ..library(MACRO_CLOSES) };
        program.full().every("macro-closes", OPEN, |what, did| {
            did.is_published(what, (7, 44));
            assert_eq!(did.summary.get("skipped_includes"), None, "{what}: {}", did.text);
        });
    }
}

// The declaration covers that build, and the summary does not list the include.
#[test]
fn a_header_name_that_a_macro_closes_is_not_listed() {
    library(MACRO_CLOSES).every("macro-closes-closed", &[], |what, did| {
        did.is_published(what, (7, 44));
        assert_eq!(did.summary.get("skipped_includes"), None, "{what}: {}", did.text);
    });
}

// The same header, where another reader of the run enters it: what it holds is
// known, so nothing is said of it.
#[test]
fn a_header_that_another_reader_enters_is_not_listed_as_unread_open_world() {
    let own_cpp = format!("#include \"dep/more.h\"\n{OWN_CPP}");
    header_library("#if DEP_USES_OWN\n#include \"more.h\"\n#endif\n")
        .with("dep/more.h", "#pragma once\n")
        .with("code/own/own.cpp", &own_cpp)
        .every("read-elsewhere", OPEN, |what, did| {
            did.is_published(what, (8, 8));
            assert_eq!(did.summary.get("skipped_includes"), None, "{what}: {}", did.text);
        });
}

// Known limit (`spec/landed/verify/WP-242.md` §6): a read-only header that no
// reader enters and that includes owned code. Published, wrong, with the
// header named in the summary, whether a command names the macro or not.
#[test]
fn known_wrong_an_unread_header_that_includes_owned_code_is_only_counted_open_world() {
    for flags in [&[][..], &["-DDEP_USES_OWN=0"]] {
        let program = library("#if DEP_USES_OWN\n#include \"more.h\"\n#endif\n")
            .with("dep/more.h", "#include \"own/own.h\"\n");
        Program { flags: [flags; 2], ..program }.full().every("unread", OPEN, |what, did| {
            did.is_published(what, (7, 44));
            let said = did.summary.get("skipped_includes").unwrap();
            let files = said.get("unread_files").and_then(Value::as_array).unwrap();
            let [Value::Str(file)] = files else { panic!("{files:?}") };
            assert!(file.ends_with("/dep/more.h"), "{what}: {file}");
        });
    }
}

/// A library whose header calls the owned `g(int)` in the configuration
/// `LIB_OWN`, and its own `g(...)` once that has moved: 15 becomes 48. Every
/// command of the run has `-DLIB_OWN=0`. `t` is the unit that reads it.
fn optional_part(t: &str) -> Program<'static> {
    let off: &[&str] = &["-DLIB_OWN=0"];
    let files = [
        ("code/a.h", "#pragma once\nnamespace legacy { int f(); }\n"),
        ("code/b.h", "#pragma once\nnamespace legacy { int g(int); }\n"),
        (
            "code/own/own.cpp",
            "#include \"a.h\"\n#include \"b.h\"\n\
             namespace legacy { int f() { return 3; } int g(int) { return f() + 4; } }\n",
        ),
        (
            "dep/dep.h",
            "#pragma once\nnamespace legacy { inline int g(...) { return 40; } }\n\
             #if LIB_OWN\n#include \"../code/b.h\"\n\
             namespace legacy { inline int lib() { return g(1) - 2; } }\n\
             #else\nnamespace legacy { inline int lib() { return 5; } }\n#endif\n",
        ),
        ("code/t.cpp", t),
        (
            "code/m.cpp",
            "#include \"a.h\"\n#include \"b.h\"\nint t();\n\
             int main() { return legacy::f() + legacy::g(1) + t(); }\n",
        ),
    ];
    let files = files.map(|(file, text)| (file, text.to_owned())).to_vec();
    Program {
        files,
        flags: [off; 2],
        other: &["-ULIB_OWN", "-DLIB_OWN=1"],
        more: &["code/t.cpp"],
        ..header_only("")
    }
    .full()
}

/// A reader of the library that holds no name that moves, only one of its
/// own, or one of a shared header too.
const OPTIONAL_READERS: [(&str, &str); 3] = [
    ("none", "#include \"dep/dep.h\"\nint t() { return legacy::lib(); }\n"),
    (
        "own",
        "#include \"dep/dep.h\"\n\
         namespace legacy { static int q() { return lib(); } }\n\
         int t() { return legacy::q(); }\n",
    ),
    (
        "shared",
        "#include \"dep/dep.h\"\n#include \"a.h\"\n\
         namespace legacy { static int q() { return lib() + f() - 3; } }\n\
         int t() { return legacy::q(); }\n",
    ),
];

// In each the skipped include of the owned header stops the change.
#[test]
fn a_librarys_optional_part_is_judged_whatever_its_reader_moves_open_world() {
    let at = ("dep/dep.h", 4);
    for (reader, t) in OPTIONAL_READERS {
        let name = format!("optional-{reader}");
        optional_part(t).every(&name, OPEN, |what, did| {
            did.publishes_nothing(what);
            let row = did.only(what, at, "\"../code/b.h\"", "/code/b.h");
            assert_eq!(get_str(row, "answer"), Some("refused"), "{what}");
            // The gate refuses it, after a stay of each mover that the reader
            // holds or reads. The judge has no reader to blame without one.
            let engine = what.contains(ENGINE[0]);
            let stop = if engine { "gate_rejected" } else { "unattributed_ownership" };
            if engine {
                let kept = stays(&did.summary);
                let kept: Vec<_> = kept.iter().map(|(units, why, _)| (&units[..], *why)).collect();
                let of_file = (&["legacy::q()"][..], "file");
                let of_header = (&["legacy::f()"][..], "inputs");
                let all = [of_file, of_header];
                let expected = if reader == "none" {
                    &[]
                } else if reader == "own" {
                    &all[..1]
                } else {
                    &all[..]
                };
                assert_eq!(kept, expected, "{what}");
            }
            assert_eq!(get_str(&did.summary, "stop_reason"), Some(stop), "{what}: {}", did.text);
            if stop == "gate_rejected" {
                // No edit reaches the reader, and WP-623 accepts it. That
                // does not switch the gate off.
                let control = wp463_ladders::report(&did.summary).get("judged_control").unwrap();
                assert_eq!(get_u64(control, "unchanged"), Some(1), "{what}: {control:?}");
            }
        });
    }
}

// Each is published, its include is listed, and the other configuration, which
// is not in the database, has the other value.
#[test]
fn a_librarys_optional_part_is_published_and_listed_whatever_its_reader_moves() {
    let at = ("dep/dep.h", 4);
    for (reader, t) in OPTIONAL_READERS {
        optional_part(t).every(&format!("optional-{reader}"), &[], |what, did| {
            did.is_published(what, (15, 15));
            assert!(did.other_before.iter().all(|&v| v == 15), "{what}: {:?}", did.other_before);
            let other = did.other_after.as_ref().unwrap();
            assert!(other.iter().all(|&v| v == 48), "{what}: {other:?}");
            let row = did.only(what, at, "\"../code/b.h\"", "/code/b.h");
            assert_eq!(get_str(row, "answer"), Some("closed world"), "{what}");
        });
    }
}

/// `slip` stage by stage on one program at C++20, in one store.
struct Staged {
    /// Holds the program and the store; removed with it.
    _root: case_scratch::Scratch,
    store: String,
    plan: String,
}

impl Staged {
    fn slip(&self, args: &[&str]) -> (i32, String, String) {
        run_slip_env(&os(&[args, &["--store", &self.store]].concat()), None)
    }

    /// `slip units --diff` of round 1 on the `<order>` of `code/m.cpp`.
    fn diff_order(&self) -> (i32, String, String) {
        let units = ["units", "--plan", &self.plan, "--only", "m.cpp", "--fields"];
        let listed = self.slip(&units).1;
        let order = listed.lines().find(|l| l.contains("\torder\t")).unwrap();
        let key = order.split('\t').nth(1).unwrap();
        self.slip(&[&units[..], &["--diff", key, "--round", "1"]].concat())
    }

    /// `slip check` of round 1 of `legacy::size` to `length`. With `lacks`,
    /// the database has an entry for that file, which is not there. The
    /// options are those of `slip plan`, and of both `slip map` and `slip check`.
    fn check(
        name: &str,
        program: &Program<'_>,
        lacks: Option<&str>,
        [planned, selected]: [&[&str]; 2],
    ) -> (Staged, String) {
        let root = test_root(name);
        let src = root.join("src");
        let own = [("code/own/own.h", OWN_H.to_owned()), ("code/own/own.cpp", OWN_CPP.to_owned())];
        for (file, text) in own.iter().chain(&program.files) {
            fs::create_dir_all(src.join(file).parent().unwrap()).unwrap();
            fs::write(src.join(file), text).unwrap();
        }
        let at = src.to_str().unwrap();
        let compiler = oracle::oracle().as_command_word().to_str().unwrap();
        let entries: Vec<String> = ["code/m.cpp", "code/own/own.cpp"]
            .into_iter()
            .chain(lacks)
            .map(|file| {
                format!(
                    "{{\"directory\": \"{at}\", \"file\": \"{at}/{file}\", \"arguments\": \
                     [\"{compiler}\", \"-std=c++20\", \"-I{at}/code\", \"-I{at}\", \"-c\", \
                     \"{at}/{file}\"]}}"
                )
            })
            .collect();
        let db = root.join("compile_commands.json");
        fs::write(&db, format!("[{}]", entries.join(",\n"))).unwrap();
        let store = root.join("store").to_str().unwrap().to_owned();
        let mut run = Staged { _root: root, store, plan: String::new() };
        let plan = ["plan", "--db", db.to_str().unwrap()];
        run.plan = word(&run.slip(&[&plan, planned].concat()), "plan");
        let (code, dep) = (format!("{at}/code"), format!("{at}/dep"));
        let map = [
            "map",
            "--plan",
            &run.plan,
            "--from",
            "legacy::size",
            "--to",
            "length",
            "--owned",
            &code,
            "--readonly",
            &dep,
            "-j1",
        ];
        let mapped = run.slip(&[&map[..], selected].concat());
        assert_eq!(mapped.0, 0, "{mapped:?}");
        let round = ["--plan", &run.plan, "--round", "1"];
        let edits = word(&run.slip(&[&["reduce"][..], &round].concat()), "edits");
        let check = [&["check"][..], &round, &["--edits", &edits, "-j1"], selected].concat();
        let (_, out, err) = run.slip(&check);
        let said = format!("{out}\n{err}");
        (run, said)
    }
}

// A stored walk that neither world repeats is an error that names both
// replays, and nothing is printed.
#[test]
fn units_diff_refuses_a_walk_that_neither_world_repeats() {
    let (run, _) = Staged::check("units-diff-neither", &library(NAMES_OWNED), None, [&[], &[]]);
    let store = Store::open(Path::new(&run.store), Access::Shared).unwrap();
    let plan = Digest::from_hex(&run.plan).unwrap();
    let last = store.latest_run_of_round(&plan, Phase::Verify, 1).unwrap().unwrap();
    let mut record = RunRecord::from_bytes(&last).unwrap();
    // The shard of `code/m.cpp` gets the digests of `code/own/own.cpp`.
    let read = |observer: &Digest| {
        let bytes = store.read_shard(&plan, Phase::Verify, 1, observer).unwrap().unwrap();
        Shard::from_bytes(&bytes).unwrap()
    };
    let main =
        |s: &Shard| s.inputs.as_ref().unwrap().iter().any(|f| f.path.ends_with(b"/code/m.cpp"));
    let shards = record.jobs.iter().map(|j| read(&j.observer));
    let (mut post, own): (Vec<_>, Vec<_>) = shards.partition(main);
    post[0].digests.clone_from(&own[0].digests);
    let stored = post[0].digests.as_ref().unwrap().tu;
    let (reader, bytes) = (post[0].observer, post[0].to_bytes());
    let id = store.publish_shard(&plan, Phase::Verify, 1, &reader, &bytes).unwrap();
    record.jobs.iter_mut().find(|j| j.observer == reader).unwrap().shard = Some(id);
    let started = record.run.started_unix_ns;
    store.publish_run(&plan, Phase::Verify, 1, started, &record.to_bytes()).unwrap();
    drop(store);

    let (code, out, err) = run.diff_order();
    assert_eq!((code, &*out), (3, ""), "{err}");
    let differs = format!("post-image TU digest differs: stored {stored}, replay ");
    let replays: Vec<_> = err.split(&differs).skip(1).map(|r| r.split_at(64)).collect();
    let [(closed, a), (open, b)] = replays[..] else { panic!("{err}") };
    assert_ne!(closed, open, "{err}");
    assert!(a.starts_with(" (closed world); ") && b.starts_with(" (open world)"), "{err}");
}

/// The word after `key` on the line that starts with it.
fn word(said: &(i32, String, String), key: &str) -> String {
    let line =
        said.1.lines().find_map(|l| l.strip_prefix(key)).unwrap_or_else(|| panic!("{said:?}"));
    line.split_whitespace().next().unwrap().to_owned()
}

// `slip check` answers as `slip migrate run` does
// (`a_closed_world_with_a_compile_left_out_does_not_hold`): it names what the
// closed world lacks, and does not ask for a declaration.
#[test]
fn check_names_the_compile_that_keeps_a_closed_world_from_holding() {
    let ask = "leave out `--open-world`";
    let lacks = Some("code/none.cpp");
    let program = library(NAMES_OWNED);
    let (_, said) = Staged::check("check-left-out", &program, lacks, [&[], &[]]);
    assert!(said.contains("skipped include \"own/own.h\" at "), "{said}");
    let why = "the closed world does not hold: ";
    let line = said.lines().find(|l| l.contains(why)).unwrap_or_else(|| panic!("{said}"));
    assert!(line.contains("/code/none.cpp left out ("), "{line}");
    assert!(!said.contains(ask), "{said}");
}

#[test]
fn check_says_how_to_close_the_world_open_world() {
    let program = library(NAMES_OWNED);
    let (_, said) = Staged::check("check-open", &program, Some("code/none.cpp"), [OPEN, &[]]);
    assert!(said.contains("leave out `--open-world`"), "{said}");
    assert!(!said.contains("does not hold"), "{said}");
}

/// `slip units --diff` on the `<order>` of `code/m.cpp` answers `equal`: the
/// replay had the skipped includes that the stored walk had, else its digest
/// differs and the command fails. `answer` ends the one line that `slip check`
/// prints of a skipped include; `None`: there is none.
fn units_diff_replays(program: &Program<'_>, options: [&[&str]; 2], answer: Option<&str>) {
    let (run, said) = Staged::check("units-diff", program, None, options);
    let row = said.lines().find(|l| l.contains("skipped include \"") && l.contains(" at "));
    assert_eq!(row.is_some(), answer.is_some(), "{said}");
    assert!(row.zip(answer).is_none_or(|(row, answer)| row.ends_with(answer)), "{said}");
    let diff = run.diff_order();
    assert_eq!(diff.0, 0, "{answer:?}: {diff:?}");
    // The walk's rows stand beside the unit, not in it.
    assert!(diff.1.lines().any(|l| l == "equal"), "{answer:?}: {}", diff.1);
}

/// The library's own file has the name, though an owned one has it too: no row.
fn answered_by_the_library() -> Program<'static> {
    library("#if DEP_USES_OWN\n#include \"more.h\"\n#endif\n")
        .with("dep/more.h", "")
        .with("code/own/more.h", "")
}

#[test]
fn units_diff_replays_a_reader_that_a_skipped_include_refuses_open_world() {
    units_diff_replays(&library(NAMES_OWNED), [OPEN, &[]], Some(": refused"));
    // Nothing is found for the name, and an owned file's path ends with it: the replay
    // needs the names of the owned files for this row.
    units_diff_replays(&library(NAMES_BY_NAME), [OPEN, &[]], Some(": refused"));
    units_diff_replays(&answered_by_the_library(), [OPEN, &[]], None);
}

// The closed world that holds, and one that does not since the check did not
// select every command. The store does not say which of the two the check had.
#[test]
fn units_diff_replays_a_reader_in_the_world_of_its_check() {
    units_diff_replays(&library(NAMES_OWNED), [&[], &[]], Some(": closed world"));
    units_diff_replays(&library(NAMES_OWNED), [&[], &["--only", "m.cpp"]], Some(": refused"));
}
