//! `slip rename --renames`: several renames in one run
//! (`spec/landed/edits/WP-1005.md`). Where the same renames one after the
//! other are written, the one run writes the same bytes, and the result is
//! built and has the value of the source. Work package WP-1005.

use std::collections::BTreeMap;

use super::wp957::COMPARE;
use super::{Out, Shard, Tree, oracle, proc, run_bounded};

/// A line of the file: old name, new identifier, kind.
type Line<'a> = (&'a str, &'a str, &'a str);

#[derive(Default)]
struct Case<'a> {
    name: &'a str,
    files: &'a [(&'a str, &'a str)],
    units: &'a [&'a str],
    lines: &'a [Line<'a>],
    /// More arguments of every `slip rename`.
    more: &'a [&'a str],
}

impl Case<'_> {
    fn tree(&self, what: &str) -> Tree {
        let t = Tree::new(&format!("wp1005-{}-{what}", self.name));
        for (path, text) in self.files {
            t.write(path, text);
        }
        t.db(self.units);
        t.write("cdb.json", &t.read("cdb.json").replace("c++17", "gnu++23 -Idep"));
        t
    }

    fn run(&self, t: &Tree, names: &[&str]) -> Out {
        let plan = t.slip(&["plan", "--db", "cdb.json", "--store", "store"]);
        assert_eq!(plan.code(), Some(0), "{plan:?}");
        let id = plan.id("plan");
        let mut args = vec!["rename", "--plan", &id];
        args.extend(names);
        args.extend(["--owned", "src", "--store", "store", "-j", "2", "--write"]);
        args.extend(["--report", "report.json"]);
        args.extend(self.more);
        t.slip(&args)
    }

    /// `slip rename --from --to --kind`.
    fn one(&self, t: &Tree, (from, to, kind): Line<'_>) -> Out {
        self.run(t, &["--from", from, "--to", to, "--kind", kind])
    }

    /// `slip rename --renames`, its first line a comment: rename `i` is on
    /// line `i + 2`.
    fn batch(&self, t: &Tree) -> Out {
        let lines =
            self.lines.iter().map(|(from, to, kind)| format!("rename {from} {to} {kind}\n"));
        t.write("renames.txt", &format!("# the renames\n{}", lines.collect::<String>()));
        self.run(t, &["--renames", "renames.txt"])
    }

    /// The units built, linked and run: the exit status.
    #[track_caller]
    fn value(&self, t: &Tree) -> Option<i32> {
        let mut c = oracle::oracle().link();
        c.env("TMPDIR", t.path("")).current_dir(t.path(""));
        c.args(["-std=gnu++23", "-Idep", "-w", "-o", "m"]).args(self.units);
        let out = run_bounded(c);
        assert_eq!(out.code(), Some(0), "{out:?}");
        run_bounded(proc::built(&t.path("m"))).code()
    }

    /// The renames one after the other and in one run write the same bytes,
    /// other than the source's, with the source's value. The one run's log.
    #[track_caller]
    fn as_the_sequence(&self) -> (Tree, Out) {
        let one = self.tree("one-by-one");
        let (source, value) = (one.snapshot(), self.value(&one));
        for line in self.lines {
            let out = self.one(&one, *line);
            assert_eq!(out.code(), Some(0), "{line:?}: {out:?}");
        }
        let t = self.tree("batch");
        let out = self.batch(&t);
        assert_eq!(out.code(), Some(0), "{out:?}");
        assert_ne!(t.snapshot(), source, "{out:?}");
        assert_eq!(t.snapshot(), one.snapshot(), "{out:?}");
        assert_eq!(self.value(&t), value);
        (t, out)
    }

    /// One run, refused, with nothing written.
    #[track_caller]
    fn refused(&self, code: i32) -> Out {
        let t = self.tree("batch");
        let source = t.snapshot();
        let out = self.batch(&t);
        assert_eq!(out.code(), Some(code), "{out:?}");
        assert_eq!(t.snapshot(), source, "{out:?}");
        assert!(!out.has_line("written "), "{out:?}");
        out
    }
}

/// The last lines of the log, one for each rename.
fn ends(out: &Out) -> Vec<&str> {
    out.stdout.lines().filter(|l| l.starts_with("rename ")).collect()
}

fn starting<'a>(out: &'a Out, with: &str) -> Vec<&'a str> {
    out.stdout.lines().filter(|l| l.starts_with(with)).collect()
}

const ONE: &[&str] = &["src/a.cpp"];

// T1.
#[test]
fn wp1005_two_classes_of_one_namespace() {
    let text = "namespace n {\n\
        struct Alpha { int a = 3; Alpha() {} ~Alpha() {} };\n\
        struct Beta : Alpha { int b = 4; };\n}\n\
        int main() { n::Beta b; n::Alpha &a = b; return a.a * 10 + b.b; }\n";
    let case = Case {
        name: "classes",
        files: &[("src/a.cpp", text)],
        units: ONE,
        lines: &[("n::Alpha", "First", "class"), ("n::Beta", "Second", "class")],
        ..Case::default()
    };
    let (t, out) = case.as_the_sequence();
    assert!(t.read("src/a.cpp").contains("struct Second : First { int b = 4; };"));
    let want = [
        "rename 2 n::Alpha -> First: accepted in 1 readers, refused in 0",
        "rename 3 n::Beta -> Second: accepted in 1 readers, refused in 0",
    ];
    assert_eq!(ends(&out), want, "{out:?}");
    let last: Vec<&str> = out.stdout.lines().rev().take(2).collect();
    assert_eq!(last, [want[1], want[0]], "{out:?}");
    let places = [
        "line 2: renamed 5 places; 0 written unjudged; 0 left",
        "line 3: renamed 2 places; 0 written unjudged; 0 left",
    ];
    assert_eq!(starting(&out, "line "), places, "{out:?}");
    let total = ["renamed 7 places; 0 written unjudged; 0 left"];
    assert_eq!(starting(&out, "renamed "), total, "{out:?}");
}

// T2, in a reader that only the rule for fresh names decides.
#[test]
fn wp1005_a_class_and_a_function_that_takes_it() {
    let text = format!(
        "{COMPARE}namespace n {{\nstruct Box {{ int v; }};\n\
         inline int open(Box b) {{ return b.v; }}\n}}\n\
         int main() {{ return n::open(n::Box{{7}}) + open(n::Box{{1}}); }}\n"
    );
    let case = Case {
        name: "class-function",
        files: &[("src/a.cpp", &text)],
        units: ONE,
        lines: &[("n::Box", "Crate", "class"), ("n::open", "unpack", "function")],
        ..Case::default()
    };
    let (t, out) = case.as_the_sequence();
    let report = super::wp957::report(&t);
    let rows = report.get("fresh_name").and_then(|r| r.as_array()).unwrap();
    assert_eq!(rows.len(), 2, "one for each rename: {out:?}");
}

// T3.
#[test]
fn wp1005_an_overload_set_and_a_variable() {
    let text = "namespace n {\nint limit = 5;\nint cut(int x) { return x < limit ? x : limit; }\n\
        int cut(long x) { return cut(int(x)) + 1; }\ntemplate <class T> int cut(T *p) { return cut(*p); }\n}\n\
        int main() { int i = 9; return n::cut(i) + n::cut(2L) + n::cut(&i) + n::limit; }\n";
    let case = Case {
        name: "overloads",
        files: &[("src/a.cpp", text)],
        units: ONE,
        lines: &[("n::cut", "clip", "function"), ("n::limit", "bound", "variable")],
        ..Case::default()
    };
    case.as_the_sequence();
}

// T4: the two old last names are one spelling, and what one rename must keep
// the other changes.
#[test]
fn wp1005_one_old_last_name_in_two_namespaces() {
    let text = "namespace a { inline int size(int x) { return x; } }\n\
        namespace b { inline int size(int x) { return 2 * x; } }\n\
        namespace c { inline int size(int x) { return 3 * x; } }\n\
        int main() { return a::size(1) + b::size(2) + c::size(3); }\n";
    let case = Case {
        name: "last-name",
        files: &[("src/a.cpp", text)],
        units: ONE,
        lines: &[("a::size", "length", "function"), ("b::size", "extent", "function")],
        ..Case::default()
    };
    let (t, _) = case.as_the_sequence();
    assert!(t.read("src/a.cpp").contains("a::length(1) + b::extent(2) + c::size(3)"));
    no_claimed_place_is_uncovered(&t);
}

const FIVE: [Line<'_>; 5] = [
    ("n::Alpha", "First", "class"),
    ("n::make", "build", "function"),
    ("n::total", "sum", "variable"),
    ("n::Beta", "Second", "class"),
    ("n::add", "plus", "function"),
];

const FIVE_FILES: [(&str, &str); 5] = [
    (
        "src/one.h",
        "#pragma once\nnamespace n { struct Alpha { int v; }; Alpha make(int); extern int total; }\n",
    ),
    (
        "src/two.h",
        "#pragma once\n#include \"one.h\"\n\
         namespace n { struct Beta { Alpha a; }; int add(const Beta &); }\n",
    ),
    (
        "src/a.cpp",
        "#include \"one.h\"\nnamespace n { int total = 0; Alpha make(int v) { ++total; return Alpha{v}; } }\n",
    ),
    (
        "src/b.cpp",
        "#include \"two.h\"\nint other();\nnamespace n { int add(const Beta &b) { return b.a.v + total; } }\n\
         int main() { n::Beta b{n::make(4)}; return n::add(b) + other(); }\n",
    ),
    ("src/c.cpp", "int other() { return 20; }\n"),
];

/// A place that one rename claims is no uncovered place of the other, though
/// both look for one spelling.
#[track_caller]
fn no_claimed_place_is_uncovered(t: &Tree) {
    let mut seen = 0;
    for (name, bytes) in objects(t, "store") {
        if !name.contains("map.1/") {
            continue;
        }
        let shard = Shard::from_bytes(&bytes).unwrap();
        let lines: Vec<_> = (0..2).map(|k| shard.line(k).unwrap()).collect();
        // One owned file: a claim's file and a place's input are that one.
        let claims: Vec<_> =
            lines.iter().flat_map(|(e, _)| &e.claims).map(|c| (c.lo, c.hi)).collect();
        for u in lines.iter().flat_map(|(_, uncovered)| *uncovered) {
            assert!(!claims.contains(&(u.lo, u.hi)), "{u:?}: {claims:?}");
        }
        seen += claims.len();
    }
    assert_ne!(seen, 0);
}

// A class, a variable and a function of one last name: two of them renamed.
#[test]
fn wp1005_one_old_last_name_of_a_class_and_a_function() {
    let text = "namespace a { struct probe { int v; probe(int x) : v(x) {} ~probe() {} }; }\n\
        namespace b { inline int probe(int x) { return 2 * x; } }\n\
        namespace c { inline int probe = 3; }\n\
        int main() { return a::probe(1).v + b::probe(2) + c::probe; }\n";
    let case = Case {
        name: "last-name-kinds",
        files: &[("src/a.cpp", text)],
        units: ONE,
        lines: &[("a::probe", "sonde", "class"), ("b::probe", "twice", "function")],
        ..Case::default()
    };
    let (t, _) = case.as_the_sequence();
    assert!(t.read("src/a.cpp").contains("a::sonde(1).v + b::twice(2) + c::probe"));
    no_claimed_place_is_uncovered(&t);
}

// The same with undecided keys. One after the other both are accepted, each
// by the rule for fresh names. The one run is refused, and says why: the rule
// knows a name by its letters, and both entities go back to one spelling. A
// limit of the one run, on the side of refusing (the spec, §6).
#[test]
fn wp1005_one_old_last_name_with_undecided_keys() {
    let text = format!(
        "{COMPARE}namespace a {{ inline int measure(int x) {{ return x; }} }}\n\
         namespace b {{ inline int measure(int x) {{ return 2 * x; }} }}\n\
         int main() {{ return a::measure(1) + b::measure(2); }}\n"
    );
    let case = Case {
        name: "last-name-undecided",
        files: &[("src/a.cpp", &text)],
        units: ONE,
        lines: &[("a::measure", "gauge_one", "function"), ("b::measure", "gauge_two", "function")],
        ..Case::default()
    };
    let one = case.tree("one-by-one");
    let value = case.value(&one);
    for line in case.lines {
        let alone = case.one(&one, *line);
        assert_eq!(alone.code(), Some(0), "{line:?}: {alone:?}");
    }
    assert!(one.read("src/a.cpp").contains("a::gauge_one(1) + b::gauge_two(2)"));
    assert_eq!(case.value(&one), value);

    let out = case.refused(1);
    for now in ["gauge_one", "gauge_two"] {
        let why = format!(
            "  records fails: another rename of the batch has the same old name in the reader: {now}"
        );
        assert!(out.has_line(&why), "{out:?}");
    }
    // Nothing else of the rule fails.
    assert_eq!(starting(&out, "  n1 holds").len(), 2, "{out:?}");
    assert_eq!(starting(&out, "  n2 holds").len(), 2, "{out:?}");
    assert_eq!(starting(&out, "  n3 holds").len(), 2, "{out:?}");
    for line in ends(&out) {
        assert!(line.ends_with("refused in 1: mismatch"), "{out:?}");
    }
}

// T5.
#[test]
fn wp1005_five_renames_over_three_sources_and_two_headers() {
    let case = Case {
        name: "five",
        files: &FIVE_FILES,
        units: &["src/a.cpp", "src/b.cpp", "src/c.cpp"],
        lines: &FIVE,
        ..Case::default()
    };
    let (t, out) = case.as_the_sequence();
    assert_eq!(t.read("src/c.cpp"), FIVE_FILES[4].1);
    // `c.cpp` reads none of the files, and `a.cpp` not the second header.
    let want = [
        "rename 2 n::Alpha -> First: accepted in 2 readers, refused in 0",
        "rename 3 n::make -> build: accepted in 2 readers, refused in 0",
        "rename 4 n::total -> sum: accepted in 2 readers, refused in 0",
        "rename 5 n::Beta -> Second: accepted in 1 readers, refused in 0",
        "rename 6 n::add -> plus: accepted in 1 readers, refused in 0",
    ];
    assert_eq!(ends(&out), want, "{out:?}");
    let states = out.value("verify:").unwrap();
    assert!(states.starts_with("verified 2, unchanged 1, "), "{states}");
}

// T6.
#[test]
fn wp1005_a_template_that_names_both_dependently() {
    let text = "namespace n {\nstruct X { int v; };\nint first(X x) { return x.v; }\n\
        int second(X x) { return x.v * 2; }\n}\n\
        template <class T> int both(T t) { return first(t) * 10 + second(t); }\n\
        int main() { return both(n::X{3}); }\n";
    let case = Case {
        name: "dependent",
        files: &[("src/a.cpp", text)],
        units: ONE,
        lines: &[("n::first", "primary", "function"), ("n::second", "backup", "function")],
        ..Case::default()
    };
    let (t, _) = case.as_the_sequence();
    assert!(t.read("src/a.cpp").contains("return primary(t) * 10 + backup(t);"));
}

// T7.
#[test]
fn wp1005_one_of_three_names_is_taken() {
    let text = "namespace n { struct A { int v; }; struct B { int v; }; struct C { int v; };\n\
        int busy = 1; }\n\
        int main() { return n::A{1}.v + n::B{2}.v + n::C{3}.v + n::busy; }\n";
    let case = Case {
        name: "taken",
        files: &[("src/a.cpp", text)],
        units: ONE,
        lines: &[("n::A", "A2", "class"), ("n::B", "busy", "class"), ("n::C", "C2", "class")],
        ..Case::default()
    };
    let out = case.refused(1);
    let want = [
        "rename 2 n::A -> A2: accepted in 1 readers, refused in 0",
        "rename 3 n::B -> busy: accepted in 0 readers, refused in 1: name_taken",
        "rename 4 n::C -> C2: accepted in 1 readers, refused in 0",
    ];
    assert_eq!(ends(&out), want, "{out:?}");
    assert!(out.has_line("refused name_taken 1"), "{out:?}");
    assert!(out.has_line("the edits were refused before any reader was judged"), "{out:?}");
    let alone = case.one(&case.tree("one"), case.lines[1]);
    assert_eq!(alone.code(), Some(1), "{alone:?}");
    assert!(alone.has_line("refused name_taken 1"), "{alone:?}");
}

/// The usage error of a file `lines`, with nothing done.
#[track_caller]
fn usage(name: &str, lines: &str, more: &[&str]) -> String {
    let t = Case { name, files: &FIVE_FILES, units: ONE, ..Case::default() }.tree("usage");
    let source = t.snapshot();
    t.write("renames.txt", lines);
    let mut args = vec!["rename", "--db", "cdb.json", "--renames", "renames.txt"];
    args.extend(["--owned", "src", "--store", "store", "--write"]);
    args.extend(more);
    let out = t.slip(&args);
    assert_eq!(out.code(), Some(2), "{out:?}");
    assert_eq!(out.stdout, "", "{out:?}");
    assert_eq!(t.snapshot(), source);
    assert!(!t.path("store").exists(), "{out:?}");
    out.stderr
}

// T8.
#[test]
fn wp1005_what_no_batch_may_have() {
    let cases = [
        (
            "old",
            "rename n::Alpha First class\n\n# again\nrename ::n::Alpha Second class\n",
            "line 4: a second rename of `n::Alpha`, which line 1 renames",
        ),
        (
            "new",
            "rename n::Alpha First class\nrename m::Beta First class\n",
            "line 2: the new name `First` is that of line 1 too",
        ),
        (
            "chain",
            "rename n::Alpha Beta class\nrename n::Beta Gamma class\n",
            "line 1: the new name `Beta` is the last part of `n::Beta`, which line 2 renames",
        ),
        (
            "swap",
            "rename n::Alpha Beta class\nrename n::Beta Alpha class\n",
            "line 2: the new name `Alpha` is the last part of `n::Alpha`, which line 1 renames",
        ),
        (
            "elsewhere",
            "rename m::Beta Gamma class\nrename n::Alpha Beta class\n",
            "line 2: the new name `Beta` is the last part of `m::Beta`, which line 1 renames",
        ),
        ("kind", "\nrename n names namespace\n", "line 2: `rename` of a `namespace`: the kind is"),
        (
            "kind-later",
            "rename n::Alpha First class\nrename n names namespace\n",
            "line 2: `rename` of a `namespace`: the kind is",
        ),
        ("other", "rename n::Alpha First class\nmoves n::Beta\n", "line 2: `moves`: not `rename "),
        ("words", "rename n::Alpha\n", "line 1: `rename` needs"),
        ("keyword", "# one\nrename n::Alpha while class\n", "line 2: "),
        ("empty", "# nothing\n", "no `rename` line"),
    ];
    for (name, lines, want) in cases {
        let err = usage(name, lines, &[]);
        assert!(err.contains(want), "{name}: {err}");
    }
    for option in [["--from", "n::Alpha"], ["--to", "First"], ["--kind", "class"]] {
        let err = usage(&option[0][2..], "rename n::Alpha First class\n", &option);
        let want = format!("`--renames` cannot be given with `{}`", option[0]);
        assert!(err.contains(&want), "{err}");
    }
}

// T9: where the front end leaves keys undecided the new name must be fresh.
#[test]
fn wp1005_a_new_name_that_a_read_only_header_writes() {
    for (name, more, code) in [("seen", "", 0), ("seen-undecided", COMPARE, 1)] {
        let text = format!(
            "{more}#include \"other.h\"\nnamespace n {{ struct A {{ int v; }}; struct B {{ int v; }}; }}\n\
             int main() {{ return n::A{{1}}.v + n::B{{2}}.v + other::late(3); }}\n"
        );
        let header = "namespace other { inline int late(int x) { return x; } }\n";
        let case = Case {
            name,
            files: &[("dep/other.h", header), ("src/a.cpp", &text)],
            units: ONE,
            lines: &[("n::A", "early", "class"), ("n::B", "late", "class")],
            ..Case::default()
        };
        let alone = case.one(&case.tree("one"), case.lines[1]);
        assert_eq!(alone.code(), Some(code), "{alone:?}");
        if code == 0 {
            case.as_the_sequence();
            continue;
        }
        let out = case.refused(code);
        assert_eq!(out.value("state"), alone.value("state"), "{out:?}");
        let want = [
            "rename 2 n::A -> early: accepted in 0 readers, refused in 1: mismatch",
            "rename 3 n::B -> late: accepted in 0 readers, refused in 1: mismatch",
        ];
        assert_eq!(ends(&out), want, "{out:?}");
        let readers = starting(&out, "refused reader ");
        assert_eq!(readers.len(), 1, "{out:?}");
        assert!(readers[0].ends_with("src/a.cpp: mismatch; lines 2, 3"), "{readers:?}");
        // The first rename alone is accepted.
        let first = case.one(&case.tree("first"), case.lines[0]);
        assert_eq!(first.code(), Some(0), "{first:?}");
    }
}

/// Every object of a store: what it holds but the records of runs, which have
/// times.
fn objects(t: &Tree, store: &str) -> BTreeMap<String, Vec<u8>> {
    let mut out = BTreeMap::new();
    let mut dirs = vec![t.path(store)];
    while let Some(dir) = dirs.pop() {
        for e in std::fs::read_dir(&dir).unwrap().flatten() {
            let path = e.path();
            if path.is_dir() {
                dirs.push(path);
                continue;
            }
            let name = path.strip_prefix(t.path(store)).unwrap().to_str().unwrap().to_owned();
            if !name.contains("run") {
                out.insert(name, std::fs::read(&path).unwrap());
            }
        }
    }
    out
}

// T10.
#[test]
fn wp1005_a_file_of_one_rename_is_the_single_form() {
    let case = Case {
        name: "single",
        files: &FIVE_FILES,
        units: &["src/a.cpp", "src/b.cpp", "src/c.cpp"],
        ..Case::default()
    };
    let t = case.tree("both");
    t.write("renames.txt", "\n# one\nrename n::Alpha First class # the class\n");
    // `--quiet`: the lines that say where a run is carry seconds and sizes, which differ
    // between two runs; all else on standard error is compared.
    let run = |store: &str, names: &[&str]| {
        let mut args = vec!["rename", "--db", "cdb.json", "--store", store, "--owned", "src"];
        args.extend(["-j", "2", "--patch", "out.patch", "--relative-to", ".", "--quiet"]);
        args.extend(names);
        let out = t.slip(&args);
        assert_eq!(out.code(), Some(0), "{out:?}");
        (out.stdout, out.stderr, t.read("out.patch"))
    };
    let single = run("store-1", &["--from", "n::Alpha", "--to", "First", "--kind", "class"]);
    let file = run("store-2", &["--renames", "renames.txt"]);
    assert_eq!(single, file);
    let objects = [objects(&t, "store-1"), objects(&t, "store-2")];
    assert!(objects[0].len() > 5, "{:?}", objects[0].keys());
    assert_eq!(objects[0], objects[1]);
}

// T11.
#[test]
fn wp1005_free_in_holds_for_every_line() {
    let text = "namespace dst { struct Second { }; }\n\
        namespace n { struct Alpha { int v; }; struct Beta { int v; }; }\n\
        int main() { return n::Alpha{1}.v + n::Beta{2}.v; }\n";
    let case = |lines, more| Case {
        name: "free-in",
        files: const { &[("src/a.cpp", "")] },
        units: ONE,
        lines,
        more,
    };
    let lines = &[("n::Alpha", "First", "class"), ("n::Beta", "Second", "class")];
    let files = &[("src/a.cpp", text)][..];
    let out = Case { files, ..case(lines, &["--free-in", "dst"]) }.refused(1);
    let want = [
        "rename 2 n::Alpha -> First: accepted in 1 readers, refused in 0",
        "rename 3 n::Beta -> Second: accepted in 0 readers, refused in 1: name_taken",
    ];
    assert_eq!(ends(&out), want, "{out:?}");
    // Without the option, and with it for names that are free there.
    Case { files, ..case(lines, &[]) }.as_the_sequence();
    let lines = &[("n::Alpha", "First", "class"), ("n::Beta", "Third", "class")];
    Case { files, ..case(lines, &["--free-in", "dst"]) }.as_the_sequence();
}

/// Names of the file are those of the source, not of the image of an earlier
/// line.
#[test]
fn wp1005_a_class_and_its_member_function() {
    let text = "namespace n { struct Alpha { int f() const { return 6; } }; }\n\
        int main() { return n::Alpha{}.f(); }\n";
    let case = |lines| Case { name: "nested", files: &[], units: ONE, lines, more: &[] };
    let files = &[("src/a.cpp", text)][..];
    let lines = &[("n::Alpha", "Omega", "class"), ("n::Alpha::f", "g", "function")];
    let case_of_source = Case { files, ..case(lines) };
    let t = case_of_source.tree("batch");
    let out = case_of_source.batch(&t);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let want = "namespace n { struct Omega { int g() const { return 6; } }; }\n\
        int main() { return n::Omega{}.g(); }\n";
    assert_eq!(t.read("src/a.cpp"), want);
    assert_eq!(case_of_source.value(&t), Some(6));
    let lines = &[("n::Alpha", "Omega", "class"), ("n::Omega::f", "g", "function")];
    let out = Case { files, ..case(lines) }.refused(1);
    assert!(ends(&out)[1].ends_with("refused in 0: no_edit, no_subject"), "{out:?}");
}

/// The value of `src/a.cpp` of `t` by the second compiler, if there is one.
fn value_by_gcc(t: &Tree) -> Option<i32> {
    let gcc = oracle::find_subject(&["g++-13"])?;
    let mut c = gcc.command();
    // The driver looks for its linker there.
    c.env("PATH", std::env::var_os("PATH").unwrap());
    c.current_dir(t.path("")).args(["-std=gnu++23", "-w", "-o", "g", "src/a.cpp"]);
    let out = run_bounded(c);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let value = run_bounded(proc::built(&t.path("g"))).code();
    assert!(value.is_some(), "ended by a signal");
    value
}

/// What one rename changes the other restores: every order of the two alone
/// ends at its first rename, and the one image has the source's every value.
#[track_caller]
fn restored(name: &str, text: &str, lines: &[Line<'_>]) {
    let case = Case { name, files: &[("src/a.cpp", text)], units: ONE, lines, ..Case::default() };
    let source = case.tree("source");
    let (before, gcc) = (case.value(&source), value_by_gcc(&source));
    if gcc.is_none() {
        println!("SKIP: no g++-13: the value by the second compiler");
    }
    for line in lines {
        let out = case.one(&source, *line);
        assert_eq!(out.code(), Some(1), "{line:?}: {out:?}");
        assert_eq!(source.read("src/a.cpp"), text, "{line:?}");
    }
    let t = case.tree("batch");
    let out = case.batch(&t);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert_ne!(t.read("src/a.cpp"), text);
    assert_eq!(case.value(&t), before, "{out:?}");
    assert_eq!(value_by_gcc(&t), gcc, "{out:?}");
}

#[test]
fn wp1005_a_length_that_the_other_rename_restores() {
    let text = "namespace n { struct Alpha {}; struct Beta {}; template <class A, class B> struct Pair {}; }\n\
        template <class T> constexpr unsigned long name_size() { return sizeof(__PRETTY_FUNCTION__); }\n\
        char buffer[name_size<n::Pair<n::Alpha, n::Beta>>()];\n\
        int main() { return (int)sizeof buffer; }\n";
    restored("length", text, &[("n::Alpha", "Alphas", "class"), ("n::Beta", "Bet", "class")]);
}

#[test]
fn wp1005_a_sum_of_characters_that_the_other_rename_restores() {
    let text = "namespace n { struct Alpha {}; struct Beta {}; }\n\
        constexpr unsigned sum(n::Alpha, n::Beta) { unsigned h = 0; for (char c : __PRETTY_FUNCTION__) h += (unsigned char)c; return h; }\n\
        template <unsigned N> struct Tag { static constexpr unsigned value = N; };\n\
        int main() { return (int)(Tag<sum(n::Alpha{}, n::Beta{})>::value % 251); }\n";
    restored("sum", text, &[("n::Alpha", "Blpha", "class"), ("n::Beta", "Aeta", "class")]);
}

/// What the two lengthen together is refused, and the finding is of the choice
/// that only both change: 60 is reached by neither alone.
#[test]
fn wp1005_a_choice_that_only_both_change() {
    let text = "namespace n { struct Alpha {}; struct Beta {}; template <class A, class B> struct Pair {}; }\n\
        template <class T> constexpr unsigned long name_size() { return sizeof(__PRETTY_FUNCTION__); }\n\
        template <bool> struct Pick { static int get() { return 1; } };\n\
        template <> struct Pick<true> { static int get() { return 2; } };\n\
        int main() { return Pick<(name_size<n::Pair<n::Alpha, n::Beta>>() > 60)>::get(); }\n";
    let case = Case {
        name: "choice",
        files: &[("src/a.cpp", text)],
        units: ONE,
        lines: &[("n::Alpha", "Alphas", "class"), ("n::Beta", "Betas", "class")],
        ..Case::default()
    };
    let t = case.tree("one");
    for line in case.lines {
        let out = case.one(&t, *line);
        assert_eq!(out.code(), Some(1), "{line:?}: {out:?}");
        assert!(!out.has_line("finding changed main()"), "{out:?}");
    }
    let out = case.refused(1);
    assert!(out.has_line("finding changed main()"), "{out:?}");
    for line in ends(&out) {
        assert!(line.ends_with("refused in 1: mismatch"), "{out:?}");
    }
}

/// A dependent call of `n::S::probe`, a declared token when that is renamed.
const TOKEN: &str = "#include \"s.h\"\ntemplate <class T> int use(const T &t) { return t.probe(); }\n\
    int g() { return use(n::S{}); }\n";

const PROBE_AND_OTHER: [Line<'_>; 2] =
    [("n::S::probe", "sample", "function"), ("n::other", "extra", "function")];

// A single run has the rule for fresh names for no reader when its rename has
// a declared token anywhere. So the batch has it for no reader of that rename:
// `u.cpp` does not read the token's file.
#[test]
fn wp1005_a_declared_token_in_another_reader_refuses_as_one_after_the_other() {
    let header = "#pragma once\nnamespace n { struct S { int probe() const { return 3; } }; \
        inline int other(int x) { return x; } }\n";
    let main = format!(
        "{COMPARE}#include \"s.h\"\nint g();\n\
         int main() {{ return n::S{{}}.probe() * 10 + g() + n::other(1); }}\n"
    );
    let case = Case {
        name: "token-elsewhere",
        files: &[("src/s.h", header), ("src/t.cpp", TOKEN), ("src/u.cpp", &main)],
        units: &["src/t.cpp", "src/u.cpp"],
        lines: &PROBE_AND_OTHER,
        ..Case::default()
    };
    let alone = case.one(&case.tree("one"), case.lines[0]);
    assert_eq!(alone.code(), Some(1), "{alone:?}");
    let out = case.refused(1);
    assert!(out.has_line("  records fails: the rename has a declared token: sample"), "{out:?}");
}

// The other reader does not have the token's entity: the rename has no part in
// it, and the other line is judged there by the rule for fresh names.
#[test]
fn wp1005_a_declared_token_of_an_entity_that_the_other_reader_does_not_have() {
    let entity = "#pragma once\nnamespace n { struct S { int probe() const { return 3; } }; }\n";
    let other = "#pragma once\nnamespace n { inline int other(int x) { return x; } }\n";
    let main = format!(
        "{COMPARE}#include \"other.h\"\nint g();\nint main() {{ return g() + n::other(1); }}\n"
    );
    let case = Case {
        name: "token-no-entity",
        files: &[
            ("src/s.h", entity),
            ("src/other.h", other),
            ("src/t.cpp", TOKEN),
            ("src/u.cpp", &main),
        ],
        units: &["src/t.cpp", "src/u.cpp"],
        lines: &PROBE_AND_OTHER,
        ..Case::default()
    };
    let (t, out) = case.as_the_sequence();
    let report = super::wp957::report(&t);
    let rows = report.get("fresh_name").and_then(|r| r.as_array()).unwrap();
    assert_eq!(rows.len(), 1, "the rule is asked of the other line alone: {out:?}");
}

// The token is in a group that the other reader skips.
#[test]
fn wp1005_a_declared_token_in_a_skipped_group_refuses() {
    let header = "#pragma once\nnamespace n { struct S { int probe() const { return 3; } }; \
        inline int other(int x) { return x; } }\n\
        #ifdef USE\ntemplate <class T> int use(const T &t) { return t.probe(); }\n#endif\n";
    let token = "#define USE\n#include \"s.h\"\nint g() { return use(n::S{}); }\n";
    let main = format!(
        "{COMPARE}#include \"s.h\"\nint g();\n\
         int main() {{ return n::S{{}}.probe() * 10 + g() + n::other(1); }}\n"
    );
    let case = Case {
        name: "token-skipped",
        files: &[("src/s.h", header), ("src/t.cpp", token), ("src/u.cpp", &main)],
        units: &["src/t.cpp", "src/u.cpp"],
        lines: &PROBE_AND_OTHER,
        ..Case::default()
    };
    let out = case.refused(1);
    assert!(out.has_line("  records fails: the rename has a declared token: sample"), "{out:?}");
}

// A virtual function and its override are entities of two scopes.
#[test]
fn wp1005_an_override_set_of_several_scopes_refuses() {
    let text = format!(
        "{COMPARE}namespace n {{\n\
         struct B {{ virtual int f() {{ return 1; }} virtual ~B() = default; }};\n\
         struct D : B {{ int f() override {{ return 2; }} }};\n\
         inline int other(int x) {{ return x; }}\n}}\n\
         int call(n::B &b) {{ return b.f(); }}\n\
         int main() {{ n::D d; return call(d) * 10 + n::other(1); }}\n"
    );
    let case = Case {
        name: "override",
        files: &[("src/a.cpp", &text)],
        units: ONE,
        lines: &[("n::B::f", "g", "function"), ("n::other", "extra", "function")],
        ..Case::default()
    };
    let out = case.refused(1);
    let why = "  records fails: the rename is of entities of several scopes: g";
    assert!(out.has_line(why), "{out:?}");
}

#[test]
fn wp1005_a_place_left_of_the_second_line_is_counted() {
    let text = "#define DROP(x) 0\n\
        namespace n { inline int alpha() { return 1; } inline int beta() { return 2; } }\n\
        int main() { return n::alpha() + n::beta() + DROP(n::beta()); }\n";
    let case = Case {
        name: "left",
        files: &[("src/a.cpp", text)],
        units: ONE,
        lines: &[("n::alpha", "first", "function"), ("n::beta", "snd", "function")],
        ..Case::default()
    };
    let t = case.tree("batch");
    let out = case.batch(&t);
    assert_eq!(out.code(), Some(0), "{out:?}");
    assert!(out.has_line("state verified_with_residue"), "{out:?}");
    let places = [
        "line 2: renamed 2 places; 0 written unjudged; 0 left",
        "line 3: renamed 2 places; 0 written unjudged; 1 left",
    ];
    assert_eq!(starting(&out, "line "), places, "{out:?}");
}

/// `CHECK(x)` drops its argument in the build that is judged.
const CHECK: &str = "#ifdef TRACE\n#define CHECK(x) (x)\n#else\n#define CHECK(x) 0\n#endif\n";

// `--write-unjudged`: no build says whether the `size` of a dropped argument
// is the one of `a` or of `b`. It is left, in both orders of the lines.
#[test]
fn wp1005_unjudged_places_of_a_shared_old_name_do_not_follow_the_order_of_lines() {
    let text = format!(
        "{CHECK}namespace a {{ inline int size(int x) {{ return x; }} }}\n\
         namespace b {{ inline int size(int x) {{ return 2 * x; }} }}\n\
         int main() {{ return a::size(1) + b::size(2) + CHECK(b::size(3)); }}\n"
    );
    let a: Line<'_> = ("a::size", "length", "function");
    let b: Line<'_> = ("b::size", "extent", "function");
    let written = |name: &str, lines: &[Line<'_>]| {
        let case = Case {
            name,
            files: &[("src/a.cpp", &text)],
            units: ONE,
            lines,
            more: &["--write-unjudged"],
        };
        let t = case.tree("batch");
        let out = case.batch(&t);
        assert_eq!(out.code(), Some(0), "{out:?}");
        let places = [
            "line 2: renamed 2 places; 0 written unjudged; 1 left",
            "line 3: renamed 2 places; 0 written unjudged; 1 left",
        ];
        assert_eq!(starting(&out, "line "), places, "{out:?}");
        t.read("src/a.cpp")
    };
    let (ab, ba) = (written("unjudged-ab", &[a, b]), written("unjudged-ba", &[b, a]));
    assert_eq!(ab, ba);
    assert!(ab.contains("a::length(1) + b::extent(2) + CHECK(b::size(3))"), "{ab}");
}

// A line whose old last name no other line has writes its unjudged places, as
// it does alone, also beside two lines that share one.
#[test]
fn wp1005_unjudged_places_of_a_name_of_its_own_are_written() {
    let text = format!(
        "{CHECK}namespace a {{ inline int alpha(int x) {{ return x; }} }}\n\
         namespace b {{ inline int beta(int x) {{ return 2 * x; }} }}\n\
         int main() {{ return a::alpha(1) + b::beta(2) + CHECK(b::beta(3)) + CHECK(a::alpha(4)); }}\n"
    );
    let case = Case {
        name: "unjudged-own",
        files: &[("src/a.cpp", &text)],
        units: ONE,
        lines: &[("a::alpha", "first", "function"), ("b::beta", "snd", "function")],
        more: &["--write-unjudged"],
    };
    let (t, out) = case.as_the_sequence();
    let want = "a::first(1) + b::snd(2) + CHECK(b::snd(3)) + CHECK(a::first(4))";
    assert!(t.read("src/a.cpp").contains(want), "{out:?}");
    let places = [
        "line 2: renamed 2 places; 1 written unjudged; 0 left",
        "line 3: renamed 2 places; 1 written unjudged; 0 left",
    ];
    assert_eq!(starting(&out, "line "), places, "{out:?}");

    let text = format!(
        "{CHECK}namespace a {{ inline int size(int x) {{ return x; }} inline int own() {{ return 5; }} }}\n\
         namespace b {{ inline int size(int x) {{ return 2 * x; }} }}\n\
         int main() {{ return a::size(1) + b::size(2) + a::own() + CHECK(b::size(3)) + CHECK(a::own()); }}\n"
    );
    let case = Case {
        name: "unjudged-beside",
        files: &[("src/a.cpp", &text)],
        units: ONE,
        lines: &[
            ("a::size", "length", "function"),
            ("a::own", "mine", "function"),
            ("b::size", "extent", "function"),
        ],
        more: &["--write-unjudged"],
    };
    let t = case.tree("batch");
    let out = case.batch(&t);
    assert_eq!(out.code(), Some(0), "{out:?}");
    let want = "a::length(1) + b::extent(2) + a::mine() + CHECK(b::size(3)) + CHECK(a::mine())";
    assert!(t.read("src/a.cpp").contains(want), "{out:?}");
}

// The same where the file itself does not say that there are two: it has one
// of the entities besides the dropped `size`, or none. Alone, the rename of
// that one would write its name there, and with none both would.
#[test]
fn wp1005_an_unjudged_place_of_a_shared_old_name_is_left_in_a_file_with_one_or_none_of_them() {
    let header = "#pragma once\nnamespace a { inline int size(int x) { return x; } }\n\
        namespace b { inline int size(int x) { return 2 * x; } }\n";
    let a: Line<'_> = ("a::size", "length", "function");
    let b: Line<'_> = ("b::size", "extent", "function");
    let cases = [
        ("one", "b::size(2) + CHECK(a::size(3))", "b::extent(2) + CHECK(a::size(3))"),
        ("none", "4 + CHECK(a::size(3))", "4 + CHECK(a::size(3))"),
    ];
    for (name, before, after) in cases {
        let text = |sum: &str| format!("#include \"s.h\"\n{CHECK}int main() {{ return {sum}; }}\n");
        for (order, lines) in [("ab", [a, b]), ("ba", [b, a])] {
            let case = Case {
                name: &format!("unjudged-{name}-{order}"),
                files: &[("src/s.h", header), ("src/a.cpp", &text(before))],
                units: ONE,
                lines: &lines,
                more: &["--write-unjudged"],
            };
            let t = case.tree("batch");
            let out = case.batch(&t);
            assert_eq!(out.code(), Some(0), "{name} {order}: {out:?}");
            assert_eq!(t.read("src/a.cpp"), text(after), "{name} {order}: {out:?}");
            assert!(t.read("src/s.h").contains("int length(int x)"), "{name} {order}: {out:?}");
            assert_eq!(
                starting(&out, "renamed "),
                [match name {
                    "one" => "renamed 3 places; 0 written unjudged; 1 left",
                    _ => "renamed 2 places; 0 written unjudged; 1 left",
                }]
            );
        }
    }
}

/// WP-1065: an enumeration in a file of renames, asked for by its word; a line without
/// it is refused, as the command without `--kind` is.
#[test]
fn wp1065_an_enumeration_in_a_file_of_renames() {
    let text = "namespace n { enum E { A, B }; struct S { E e; }; int f(E e) { return e; } }\n\
        int main() { n::S s{n::E::B}; return n::f(s.e) + n::f(n::A); }\n";
    let case = Case {
        name: "enumeration",
        files: &[("src/a.cpp", text)],
        units: ONE,
        lines: &[("n::E", "Kind", "enum"), ("n::S", "Held", "class"), ("n::f", "of", "function")],
        ..Case::default()
    };
    let (t, _) = case.as_the_sequence();
    assert_eq!(
        t.read("src/a.cpp"),
        "namespace n { enum Kind { A, B }; struct Held { Kind e; }; int of(Kind e) { return e; } }\n\
         int main() { n::Held s{n::Kind::B}; return n::of(s.e) + n::of(n::A); }\n"
    );
    let lines = &[("n::E", "Kind", ""), ("n::S", "Held", "class")];
    let out = Case { name: "enumeration-no-word", lines, ..case }.refused(1);
    assert!(out.has_line("refused subject_unsupported 1"), "{out:?}");
    assert!(out.stdout.contains("renamed under the kind `enum` alone"), "{out:?}");
}
