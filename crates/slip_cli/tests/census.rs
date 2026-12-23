//! `slip census start-up` (`spec/landed/exec/WP-651.md`), with the real
//! `slip` executable.

#[path = "../../../tests/common/scratch.rs"]
mod case_scratch;
#[path = "../../../tests/common/oracle.rs"]
mod oracle;
#[path = "../../../tests/common/proc.rs"]
mod proc;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use slip_model::json::{self, Value};

const HEADER: &str = "int f(); template<class T> struct X{ static int m; };
template<class T> int X<T>::m=f();
";
/// `X<int>::m` starts with `a`: only the compiler knows the order.
const GATED: &str = "#include \"d.h\"\nint a=f(); int u(){ return X<int>::m; }\n";
/// `X<int>::m` starts alone.
const ALONE: &str = "#include \"d.h\"\nint u(){ return X<int>::m; }\n";
/// Two variables start, in the order of the source.
const ORDINARY: &str = "#include \"d.h\"\nint a=f(); int b=f();\n";
const NOTHING: &str = "#include \"d.h\"\nint a=1; int u(){ static int s=f(); return s; }\n";
const WRONG: &str = "#include \"missing.h\"\n";

struct Tree {
    root: case_scratch::Scratch,
}

/// The numbers of a summary: its first word, by the rest of the line.
type Lines = BTreeMap<String, u64>;

impl Tree {
    /// A source directory with `d.h`, the `units`, and a database with one
    /// entry per unit: its program, its standard and its text.
    fn new(name: &str, units: &[(&str, &str, &str)]) -> Tree {
        let root = case_scratch::Scratch::in_test_root_or_temp(&format!("slip-census-{name}"))
            .unwrap()
            .canonicalized()
            .unwrap();
        let src = root.join("src");
        fs::create_dir(&src).unwrap();
        fs::write(src.join("d.h"), HEADER).unwrap();
        let mut entries = Vec::new();
        for (i, (program, standard, text)) in units.iter().enumerate() {
            let main = src.join(format!("u{i}.cpp"));
            fs::write(&main, text).unwrap();
            let words: Vec<String> = program
                .split(' ')
                .chain([format!("-std={standard}").as_str(), "-c", main.to_str().unwrap()])
                .map(|w| format!("\"{w}\""))
                .collect();
            entries.push(format!(
                "{{\"directory\": \"{}\", \"file\": \"{}\", \"arguments\": [{}]}}",
                src.display(),
                main.display(),
                words.join(", ")
            ));
        }
        fs::write(root.join("db.json"), format!("[{}]", entries.join(",\n"))).unwrap();
        Tree { root }
    }

    fn out(&self) -> PathBuf {
        self.root.join("out")
    }

    /// The exit status, and both output streams.
    fn run(&self, options: &[&str]) -> (i32, String) {
        let mut cmd = proc::program(PathBuf::from(env!("CARGO_BIN_EXE_slip")));
        cmd.args(["census", "start-up", "-j", "2", "--db"]).arg(self.root.join("db.json"));
        cmd.arg("--out").arg(self.out()).args(options);
        let out = cmd.output().unwrap();
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        let _ = write!(text, "{}", String::from_utf8_lossy(&out.stderr));
        (out.status.code().unwrap_or(-1), text)
    }

    /// Runs, and gives the summary.
    #[track_caller]
    fn count(&self, options: &[&str]) -> String {
        let (status, text) = self.run(options);
        assert_eq!(status, 0, "{text}");
        let summary = fs::read_to_string(self.out().join("summary.txt")).unwrap();
        assert!(text.contains(&summary), "{text}");
        summary
    }

    fn rows(&self, name: &str) -> Vec<String> {
        fs::read_to_string(self.out().join(name)).unwrap().lines().map(str::to_owned).collect()
    }
}

fn lines(summary: &str) -> Lines {
    summary
        .lines()
        .filter_map(|l| {
            let (n, rest) = l.trim_start().split_once(' ')?;
            Some((rest.trim_start().to_owned(), n.parse().ok()?))
        })
        .collect()
}

/// `units`, `gated`, `not gated` and `FAILED`, which add up.
#[track_caller]
fn numbers(summary: &str) -> [u64; 4] {
    let lines = lines(summary);
    let one = |start: &str| {
        *lines.iter().find(|(l, _)| l.starts_with(start)).unwrap_or_else(|| panic!("{summary}")).1
    };
    let all = [one("units"), one("gated"), one("not gated"), one("FAILED")];
    assert_eq!(all[0], all[1] + all[2] + all[3], "{summary}");
    all
}

fn files(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut out: Vec<_> = fs::read_dir(dir)
        .unwrap()
        .map(|e| e.unwrap().path())
        .map(|p| (p.clone(), fs::read(p).unwrap()))
        .collect();
    out.sort();
    out
}

#[test]
fn it_counts_the_units_that_the_gate_refuses_when_a_move_reaches_them() {
    for standard in ["c++17", "c++20", "c++23"] {
        let of = |text| ("g++", standard, text);
        let tree = Tree::new("counts", &[of(GATED), of(ALONE), of(ORDINARY), of(NOTHING)]);
        let before = files(&tree.root.join("src"));
        let summary = tree.count(&[]);
        assert_eq!(numbers(&summary), [4, 1, 3, 0], "{summary}");
        assert!(summary.contains("gated: 25.0 % of the 4 units that were read"), "{summary}");
        assert!(
            summary.contains("2  an instantiated variable starts, also if it is the only one"),
            "{summary}"
        );
        assert!(summary.contains("3  any variable starts"), "{summary}");
        assert!(summary.contains("Not counted: functions that run at start-up or exit"));
        assert!(summary.contains("4  22\n"), "the default level: {summary}");
        assert!(!summary.contains("WARNING"), "{summary}");
        let rows = tree.rows("units.jsonl");
        assert_eq!(rows.len(), 1, "{rows:?}");
        assert!(rows[0].contains("u0.cpp") && rows[0].contains("[\"X<int>::m\"]"), "{rows:?}");
        assert_eq!(files(&tree.root.join("src")), before, "nothing is written in the source");
    }
}

#[test]
fn a_unit_that_gives_no_answer_is_failed_and_not_ungated() {
    let of = |text| ("g++", "c++23", text);
    let tree = Tree::new("failed", &[of(GATED), of(WRONG), of("int x=y;\n"), of(ORDINARY)]);
    let summary = tree.count(&[]);
    assert_eq!(numbers(&summary), [4, 1, 1, 2], "{summary}");
    assert!(summary.contains("1  '...' file not found"), "{summary}");
    assert!(summary.contains("gated: 50.0 % of the 2 units that were read"), "{summary}");
    assert!(summary.contains("NOT RELIABLE. 2 of 4 units were not read"), "{summary}");
    assert_eq!(tree.rows("failed.jsonl").len(), 2);

    // Killed for its time: more than 100 s of constant evaluation (measured),
    // and one second for it.
    let slow = format!(
        "{GATED}template<int N> constexpr int g(){{ int s=0; for(int i=0;i<900000;++i) s^=i; \
         return s+N; }}\n{}",
        (0..3000).fold(String::new(), |s, i| s + &format!("constexpr int c{i}=g<{i}>();\n"))
    );
    let tree = Tree::new("killed", &[of(&slow)]);
    let summary = tree.count(&["--observer-timeout", "1"]);
    assert_eq!(numbers(&summary), [1, 0, 0, 1], "{summary}");
    assert!(summary.contains("1  killed: the time limit"), "{summary}");
    assert!(summary.contains("no unit was read. This census says nothing"), "{summary}");
}

/// A unit whose worker ended without an answer is FAILED, and the next run
/// parses it.
#[test]
fn a_unit_without_an_answer_is_read_by_the_next_run() {
    let of = |text| ("g++", "c++23", text);
    let tree = Tree::new("crashed", &[of(GATED), of(ORDINARY)]);
    // 2^62 bytes: no address space has room for this stack, so on no machine
    // does a parse begin.
    let summary = tree.count(&["--worker-stack", "4294967296G"]);
    assert_eq!(numbers(&summary), [2, 0, 0, 2], "{summary}");
    assert!(summary.contains("2  the parser ended without an answer"), "{summary}");
    assert_eq!(numbers(&tree.count(&[])), [2, 1, 1, 0]);
}

#[test]
fn a_second_run_reads_only_what_is_not_counted() {
    let of = |text| ("g++", "c++23", text);
    let tree = Tree::new("resume", &[of(GATED), of(WRONG), of(ORDINARY), of(NOTHING)]);
    let first = tree.count(&["--limit", "2"]);
    assert_eq!(numbers(&first)[0], 2, "{first}");
    assert!(first.contains("This run read 2 unit(s)"), "{first}");
    let all = tree.count(&[]);
    assert_eq!(numbers(&all), [4, 1, 2, 1], "{all}");
    assert!(all.contains("This run read 2 unit(s)"), "{all}");
    let rows = tree.rows("units.jsonl");
    // Nothing is left, so nothing is read or counted twice.
    let again = tree.count(&[]);
    assert_eq!(numbers(&again), [4, 1, 2, 1], "{again}");
    assert!(again.contains("This run read 0 unit(s)"), "{again}");
    assert_eq!(tree.rows("units.jsonl"), rows);
    // A damaged or missing answer is none.
    let units: Vec<PathBuf> = files(&tree.out().join("units")).into_iter().map(|f| f.0).collect();
    assert_eq!(units.len(), 4);
    fs::write(&units[0], "x").unwrap();
    fs::remove_file(&units[1]).unwrap();
    let last = tree.count(&[]);
    assert_eq!(numbers(&last), [4, 1, 2, 1], "{last}");
    assert!(last.contains("This run read 2 unit(s)"), "{last}");
}

/// A read-only header. After a move of `E`, the call in [`BEGINS`] considers
/// `acme::hit`, which asks for `X<int>::m`.
const HIT: &str = "inline int n=0; inline int next(){return ++n;}
template<class T> struct X{ static const int m; }; template<class T> const int X<T>::m=next();
template<class T> auto af(){ return X<T>::m; } template<class T> struct C{ decltype(af<T>()) k; };
struct B{}; template<class U,class V> int hit(const U&,const V&){return 0;}
namespace legacy{ } namespace acme{ int hit(const B&,C<int>); }
";
/// Gated, and no move of `legacy` reaches it.
const UNREACHED: &str =
    "#include \"d.h\"\nint a=next(); inline int y(){ return X<int>::m; } int main(){ return a; }\n";
/// `x` starts alone. After the move `X<int>::m` starts too.
const BEGINS: &str =
    "#include \"d.h\"\nnamespace legacy{ struct E:B{}; } int x=hit(legacy::E{},0);\n";
const PLAIN: &str = "#include \"d.h\"\nnamespace legacy{ struct E:B{}; } legacy::E e;\n";

/// The count is no bound for one given move (`spec/landed/exec/WP-651.md` §2):
/// the gate refuses a unit that is not gated, and it does not ask a gated one.
#[test]
fn a_gated_unit_and_a_refused_one_can_differ_for_one_move() {
    for standard in ["c++17", "c++20", "c++23"] {
        for (name, moving, refused) in [("begins", BEGINS, true), ("plain", PLAIN, false)] {
            let of = |text| ("g++", standard, text);
            let tree = Tree::new(&format!("move-{name}"), &[of(UNREACHED), of(moving)]);
            fs::write(tree.root.join("src/d.h"), HIT).unwrap();
            assert_eq!(numbers(&tree.count(&[])), [2, 1, 1, 0]);
            let gated = tree.rows("units.jsonl");
            assert!(gated[0].contains("u0.cpp"), "{gated:?}");

            let mut cmd = proc::program(PathBuf::from(env!("CARGO_BIN_EXE_slip")));
            cmd.env("SLIP_HARNESS", "1");
            cmd.args(["migrate", "run", "-j", "1", "--from", "legacy", "--to", "acme"]);
            for (flag, path) in [
                ("--db", "db.json"),
                ("--owned", "src"),
                ("--readonly", "src/d.h"),
                ("--store", "store"),
                ("--summary", "summary.json"),
                ("--patch", "final.patch"),
            ] {
                cmd.arg(flag).arg(tree.root.join(path));
            }
            let out = cmd.output().unwrap();
            let text = String::from_utf8_lossy(&out.stderr);
            assert!(out.status.success(), "{text}");
            let read = fs::read(tree.root.join("summary.json")).unwrap();
            let Value::Object(summary) = json::parse(&read).unwrap() else { panic!() };
            let gate = summary.iter().find(|(k, _)| k == "startup_order").unwrap();
            let gate = json::write_compact(&gate.1).unwrap();
            assert!(!gate.contains("u0.cpp"), "the gated unit is not asked: {gate}");
            assert_eq!(gate.contains("u1.cpp"), refused, "{standard} {gate}");
            assert_eq!(gate.contains("order_sensitive"), refused, "{standard} {gate}");
            let patch = fs::read_to_string(tree.root.join("final.patch")).unwrap();
            assert_eq!(patch.is_empty(), refused, "{standard} {patch}");
        }
    }
}

#[test]
fn an_unknown_driver_is_read_and_a_command_that_is_none_is_named() {
    let tree = Tree::new(
        "drivers",
        &[
            ("/opt/x/bin/our-driver", "c++23", GATED),
            ("clang++-19", "c++23", ORDINARY),
            ("wrapper g++", "c++23", GATED),
            ("cl", "c++23", GATED),
            ("g++ -no-such-flag", "c++23", GATED),
        ],
    );
    let summary = tree.count(&[]);
    // The driver of another name follows the default level.
    assert_eq!(numbers(&summary), [2, 1, 1, 0], "{summary}");
    assert!(summary.starts_with("WARNING: 1 entries were left out because of"), "{summary}");
    assert!(summary.contains("NOT RELIABLE. 3 of 5 units"), "{summary}");
    assert!(summary.contains("different clang levels"), "{summary}");
    assert!(summary.contains("1  19\n") && summary.contains("1  22\n"), "{summary}");
    assert!(summary.contains("1  unsupported_compiler: cl"), "{summary}");
    assert!(summary.contains("1  malformed_entry: wrapper"), "{summary}");
    assert!(summary.contains("1  unsupported_flag: g++ -no-such-flag"), "{summary}");
    assert!(summary.contains("3  entries LEFT OUT"), "{summary}");
}

#[test]
fn what_it_cannot_do_is_an_error_of_the_tool() {
    let tree = Tree::new("errors", &[("g++", "c++23", GATED)]);
    let (status, text) = tree.run(&["--store", "s"]);
    assert_eq!(status, 2, "{text}");
    tree.count(&[]);
    fs::write(tree.out().join("tool"), "another build").unwrap();
    let (status, text) = tree.run(&[]);
    assert_eq!(status, 3, "{text}");
    assert!(text.contains("another build of slip has counted here"), "{text}");
    fs::write(tree.root.join("db.json"), "{}").unwrap();
    fs::remove_file(tree.out().join("tool")).unwrap();
    assert_eq!(tree.run(&[]).0, 3);
}
