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

use slip_exec::store::{Access, Store};

const HEADER: &str = "int f(); template<class T> struct X{ static int m; };
template<class T> int X<T>::m=f();
";
/// `X<int>::m` starts with `a`: only the compiler knows the order.
const REFUSED: &str = "#include \"d.h\"\nint a=f(); int u(){ return X<int>::m; }\n";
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

    /// `n` units of the text and of one command.
    fn of_one(name: &str, n: usize, text: &str) -> Tree {
        Tree::new(name, &vec![("g++", "c++20", text); n])
    }

    fn out(&self) -> PathBuf {
        self.root.join("out")
    }

    /// The exit status, and both output streams.
    fn run(&self, options: &[&str]) -> (i32, String) {
        self.run_under(&[], options)
    }

    /// [`Tree::run`] with `variables` set.
    fn run_under(&self, variables: &[(&str, &str)], options: &[&str]) -> (i32, String) {
        let mut cmd = proc::program(PathBuf::from(env!("CARGO_BIN_EXE_slip")));
        cmd.envs(variables.iter().copied());
        cmd.args(["census", "start-up"]);
        if !options.contains(&"--db") {
            cmd.arg("--db").arg(self.root.join("db.json"));
        }
        if !options.contains(&"-j") {
            cmd.args(["-j", "2"]);
        }
        cmd.arg("--out").arg(self.out()).args(options);
        let out = cmd.output().unwrap();
        let mut text = String::from_utf8_lossy(&out.stdout).into_owned();
        let _ = write!(text, "{}", String::from_utf8_lossy(&out.stderr));
        (out.status.code().unwrap_or(-1), text)
    }

    /// Runs, and gives the summary.
    #[track_caller]
    fn count(&self, options: &[&str]) -> String {
        self.count_under(&[], options)
    }

    #[track_caller]
    fn count_under(&self, variables: &[(&str, &str)], options: &[&str]) -> String {
        let (status, text) = self.run_under(variables, options);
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

/// The units, those that would be refused, those that would not, and `FAILED`,
/// which add up.
#[track_caller]
fn numbers(summary: &str) -> [u64; 4] {
    let lines = lines(summary);
    let one = |start: &str| {
        *lines.iter().find(|(l, _)| l.starts_with(start)).unwrap_or_else(|| panic!("{summary}")).1
    };
    let all = [one("units"), one("would be refused"), one("would not be refused"), one("FAILED")];
    assert_eq!(all[0], all[1] + all[2] + all[3], "{summary}");
    let [always, constants] = refused_by(summary);
    assert_eq!(all[1], always + constants, "{summary}");
    all
}

/// The units refused in any case, and those refused only because of undeclared
/// constants.
#[track_caller]
fn refused_by(summary: &str) -> [u64; 2] {
    let lines = lines(summary);
    ["of these in any case", "of these only because of undeclared constants"].map(|start| {
        *lines.iter().find(|(l, _)| l.starts_with(start)).unwrap_or_else(|| panic!("{summary}")).1
    })
}

/// Those of the second kind that are refused only because a constant that no
/// template makes counts.
#[track_caller]
fn by_ordinary(summary: &str) -> u64 {
    let start = "of the last ones only because an undeclared constant that NO template makes";
    *lines(summary).get(start).unwrap_or_else(|| panic!("{summary}"))
}

/// The units refused in any case where a template of another directory starts
/// something.
#[track_caller]
fn outside(summary: &str) -> u64 {
    let start = "refused in any case, and a template that starts something is declared outside";
    *lines(summary).get(start).unwrap_or_else(|| panic!("{summary}"))
}

/// A line of `starts.jsonl`: what templates start by running and as undeclared
/// constants, and the same for the others.
fn starts_row(file: &str, object: &str, counts: [u64; 4], reason: &str) -> String {
    let [ir, iu, or, ou] = counts;
    format!(
        "{{\"file\":\"{file}\",\"object\":{object},\"inst_runs\":{ir},\"inst_undeclared\":{iu},\
         \"other_runs\":{or},\"other_undeclared\":{ou},\"reason\":{reason}}}"
    )
}

/// The lines of a summary above and below the one that divides them.
#[track_caller]
fn parts(summary: &str) -> (&str, &str) {
    let (above, below) =
        summary.split_once("----- NAMES FROM YOUR CODE FROM HERE ON -----\n").expect(summary);
    assert!(!below.contains("NAMES FROM YOUR CODE"), "{summary}");
    (above, below)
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
fn it_counts_the_units_that_the_rule_would_refuse() {
    for standard in ["c++17", "c++20", "c++23"] {
        let of = |text| ("g++", standard, text);
        let tree = Tree::new("counts", &[of(REFUSED), of(ALONE), of(ORDINARY), of(NOTHING)]);
        let before = files(&tree.root.join("src"));
        let summary = tree.count(&[]);
        assert_eq!(numbers(&summary), [4, 1, 3, 0], "{summary}");
        assert!(
            summary.contains("would be refused: 25.0 % of the 4 units that were read, IF"),
            "{summary}"
        );
        assert!(
            summary.contains("2  an instantiated variable or function starts, also if"),
            "{summary}"
        );
        assert!(summary.contains("4  any variable or function starts"), "{summary}");
        for limit in [
            "the units that the start-up rule that Slip is to have refuses, not\n\
             what your compiler starts",
            "\"In any case\": refused whatever the constants do.",
            "There are two open classes, each with examples",
            "1. Only a compiler makes the variable of a template. The count is too low there, mostly",
            "as `struct S { F f = 1; };`",
            "as `void h(F f = F(1));` or\n  `void h(int a = g<int>());`",
            "also if no call takes the argument",
            "`template struct X<int>;` before the definition of a member of `X`",
            "`typeid(X<int>::m)`",
            "2. A compiler finds or runs a constant otherwise. The count can be too high or too low",
            "NOT shown to be harmless",
            "depends on a constant that the file defines only later",
            "floating arithmetic whose result is not finite, as `1.0 / 0.0`",
            "`const std::string_view names[] = {\"a\", \"b\"};`",
            "a `const` integral member with its\n  value in the class of a template",
            "`int x = 5;`",
            "Functions with the attribute `constructor` or `destructor` count, except",
            "only on a declaration after its definition",
            "Known to be too high, also \"in any case\": a variable of a template that is named only in",
            "marked `used` and not `constexpr` counts once its class is instantiated",
            "scripts/census-objects.py",
        ] {
            assert!(summary.contains(limit), "{limit}\n{summary}");
        }
        assert!(summary.contains("4  22\n"), "the default level: {summary}");
        // Where the newest GCC is not that of `g++`, the headers are doubted.
        let others = summary.replace("WARNING: the compiler of 4 units may", "");
        assert!(!others.contains("WARNING"), "{summary}");
        assert!(summary.contains("The database has 4 entries: 4 units, 0 more"), "{summary}");
        let row = format!(
            "{{\"file\":\"{}\",\"variables\":[\"X<int>::m\"],\"ordinary\":1,\"clang_level\":22,\"reason\":\"any_case\"}}",
            tree.root.join("src/u0.cpp").display()
        );
        assert_eq!(tree.rows("units.jsonl"), [row]);
        // A line for each unit that was read, whatever its answer.
        let rows = [
            ([1, 0, 1, 0], "\"any_case\""),
            ([1, 0, 0, 0], "null"),
            ([0, 0, 2, 0], "null"),
            ([0, 0, 0, 1], "null"),
        ];
        let rows = rows.iter().enumerate().map(|(i, (counts, reason))| {
            let file = tree.root.join(format!("src/u{i}.cpp"));
            starts_row(&file.display().to_string(), "null", *counts, reason)
        });
        let mut found = tree.rows("starts.jsonl");
        found.sort();
        assert_eq!(found, rows.collect::<Vec<_>>());
        assert_eq!(files(&tree.root.join("src")), before, "nothing is written in the source");
    }
}

/// `spec/landed/exec/WP-651.md` §2: the second start of a unit can be a
/// function, a member with its constant outside the class counts, and one with
/// it in the class does not.
#[test]
fn a_function_that_runs_by_itself_and_an_undeclared_constant_count() {
    let marked = format!("{ALONE}__attribute__((constructor)) static void g(){{ f(); }}\n");
    let class = |member: &str| {
        format!(
            "int f(); int a=f(); template<class T> struct C{{ {member} \
             const void* p(){{ return &C<int>::m; }}\n"
        )
    };
    let outside = class("static const int m; }; template<class T> const int C<T>::m=3;");
    // These two stay refused, whatever becomes of the other constants: g++ 13
    // and 14 run both at start-up, clang++ 19 the second one. The front end
    // finds no constant in either (Kiln WP-5584).
    let infinite = class("static double m; }; template<class T> double C<T>::m=1.0/0.0;");
    let later = class(
        "static int m; }; extern const int k; template<class T> int C<T>::m=k; \
         template struct C<int>; extern const int k=7;",
    );
    let inside = class("static const int m=3; }; template<class T> const int C<T>::m;");
    // Known to be too low with GCC: g++ 13 and 14 start `C<int>::m` in both,
    // clang++ 19 only where a constructor uses the initializer.
    let unused = "int f(); int a=f(); template<class T> struct C{ static int m; }; \
         template<class T> int C<T>::m=f(); \
         struct F{ int* p; template<class T> F(T): p(&C<T>::m){} }; struct S{ F x=1; };\n"
        .to_owned();
    let used = format!("{unused}S s(){{ return {{}}; }}\n");
    // Known to be too low with GCC: g++ 13 and 14 start `C<int>::m` in both,
    // clang++ 19 only where a call takes the argument.
    let no_call = "int f(); int a=f(); template<class T> struct C{ static int m; }; \
         template<class T> int C<T>::m=f(); template<class T> int g(){ return C<T>::m; } \
         void h(int a=g<int>());\n"
        .to_owned();
    let call = format!("{no_call}void k(){{ h(); }}\n");
    // Known to be too low with GCC: g++ 13 and 14 start `C<int>::m` at the
    // explicit instantiation, clang++ 19 does not.
    let defined_later = class("static int m; }; template struct C<int>;")
        .replace("return &C<int>::m;", "return 0;")
        + "template<class T> int C<T>::m=f();\n";
    // g++ 13 and 14 fill `t` at start-up, clang++ 19 does not.
    let table = "int f(); template<class T> struct C{ static int m; }; template<class T> int C<T>::m=f(); \
         int* p(){ return &C<int>::m; } \
         struct E{ int n; constexpr E(const char*): n(__builtin_is_constant_evaluated() ? 1 : 2){} }; \
         extern const E t[]={\"a\", \"b\"};\n"
        .to_owned();
    let fixed_table = table.replace("extern const E t[]", "constexpr E t[]");
    assert_ne!(table, fixed_table);
    // What a value in the class calls runs for `g`. A constant there runs nothing.
    let member = format!("{ALONE}struct G{{ int n=f(); }}; static G g{{}};\n");
    let constant_member = member.replace("n=f()", "n=3");
    assert_ne!(member, constant_member);
    for standard in ["c++20", "c++23"] {
        let rows = [
            (&marked, [1, 0]),
            (&outside, [0, 1]),
            (&infinite, [1, 0]),
            (&later, [1, 0]),
            (&inside, [0, 0]),
            (&unused, [0, 0]),
            (&used, [1, 0]),
            (&no_call, [0, 0]),
            (&call, [1, 0]),
            (&defined_later, [0, 0]),
            (&table, [0, 1]),
            (&fixed_table, [0, 0]),
            (&member, [1, 0]),
            (&constant_member, [0, 1]),
        ];
        for (text, by) in rows {
            let tree = Tree::new("rule", &[("g++", standard, text)]);
            let summary = tree.count(&[]);
            let refused = by[0] + by[1];
            assert_eq!(numbers(&summary), [1, refused, 1 - refused, 0], "{text}\n{summary}");
            assert_eq!(refused_by(&summary), by, "{text}\n{summary}");
            let ordinary = u64::from(text == &table || text == &constant_member);
            assert_eq!(by_ordinary(&summary), ordinary, "{text}\n{summary}");
            // A function counts as running.
            let row = [
                (&marked, [1, 0, 1, 0], "\"any_case\""),
                (&outside, [0, 1, 1, 0], "\"constants\""),
                (&table, [1, 0, 0, 1], "\"ordinary_constants\""),
                (&member, [1, 0, 1, 0], "\"any_case\""),
                (&constant_member, [1, 0, 0, 1], "\"ordinary_constants\""),
            ];
            if let Some((_, counts, reason)) = row.iter().find(|r| r.0 == text) {
                let file = tree.root.join("src/u0.cpp").display().to_string();
                let row = starts_row(&file, "null", *counts, reason);
                assert_eq!(tree.rows("starts.jsonl"), [row]);
            }
        }
    }
}

/// `spec/landed/exec/WP-651.md` §4: a refused unit is in one of two classes,
/// by whether it is refused without its undeclared constants. The names of
/// these constants come last, by the template, for the second class only. The
/// units that only an ordinary constant refuses are counted within it.
#[test]
fn the_units_refused_only_because_of_undeclared_constants_are_apart() {
    // Each definition is a member of its own, so that the table tells them apart.
    let text = |ordinary: bool, starts: bool, constants: &[&str]| {
        let mut t = "int f(); int g();\n".to_owned();
        if ordinary {
            t += "int a=f();\n";
        }
        if starts {
            t += "template<class T> struct S{ static int m; }; template<class T> int S<T>::m=f();\n\
                  int* s(){ return &S<int>::m; }\n";
        }
        for name in constants {
            let _ = write!(
                t,
                "template<class T> struct {name}{{ static int m; }}; template<class T> int {name}<T>::m=3;\n\
                 int* u(){{ return &{name}<int>::m; }} int* u(int){{ return &{name}<char>::m; }}\n"
            );
        }
        t
    };
    // In any case: with no constant, and with one beside two other starts.
    let (plain, both) = (text(true, true, &[]), text(true, true, &["InBoth"]));
    // Only because of constants: beside an ordinary start, beside an
    // instantiated one, and by themselves.
    let beside = text(true, false, &["Beside"]);
    let one_more = text(false, true, &["Beside"]);
    let alone = text(false, false, &["Alone"]);
    let nothing = text(true, false, &[]);
    // An ordinary constant beside an instantiated start, beside a constant of
    // a template, beside both, and where the unit is refused without it.
    let ordinary = "int Ordinary=5;\n";
    let last = text(false, true, &[]) + ordinary;
    let after = text(true, false, &["Beside"]) + ordinary;
    let any_case = text(true, true, &[]) + ordinary;
    let harmless = text(true, false, &[]) + ordinary;
    for standard in ["c++20", "c++23"] {
        let of = |text| ("g++", standard, text);
        let units = [
            &plain, &both, &beside, &one_more, &alone, &nothing, &last, &after, &any_case,
            &harmless,
        ];
        let tree = Tree::new("classes", &units.map(|t| of(t.as_str())));
        let summary = tree.count(&[]);
        assert_eq!(numbers(&summary), [10, 8, 2, 0], "{summary}");
        assert_eq!(refused_by(&summary), [3, 5], "{summary}");
        assert_eq!(by_ordinary(&summary), 1, "{summary}");
        assert!(summary.contains("of these in any case: 30.0 %"), "{summary}");
        assert!(summary.contains("only because of undeclared constants: 50.0 %"), "{summary}");
        assert!(summary.contains("counts too: 10.0 %"), "{summary}");
        let (before, names) = parts(&summary);
        assert!(names.contains("make in the 5 units that would be refused"), "{names}");
        let table = "are not named:\n        3  Beside::m\n        1  Alone::m\n";
        assert!(names.ends_with(table), "{names}");
        for name in ["Beside", "Alone", "InBoth", "S::m", "Ordinary"] {
            assert!(!before.contains(name), "{summary}");
        }
        assert!(!names.contains("InBoth") && !names.contains("S::m"), "{summary}");
        let rows = tree.rows("units.jsonl");
        for (i, reason) in [
            (0, "any_case"),
            (1, "any_case"),
            (2, "constants"),
            (3, "constants"),
            (4, "constants"),
            (6, "ordinary_constants"),
            (7, "constants"),
            (8, "any_case"),
        ] {
            let row = rows.iter().find(|r| r.contains(&format!("/u{i}.cpp\""))).unwrap();
            assert!(row.ends_with(&format!("\"reason\":\"{reason}\"}}")), "{row}");
        }
    }
}

/// `spec/landed/exec/WP-651.md` §3: what is refused in any case is counted apart
/// where the template that starts something is of no directory with a unit.
#[test]
fn a_template_of_another_directory_is_counted_apart() {
    let lib = |rest: &str| format!("#include \"../lib/l.h\"\n{rest}");
    let inside = "int b=f(); int* v(){ return &sub::Y<int>::m; }\n";
    let texts = [
        // In any case: with `lib`, with a directory below `src`, with both.
        lib("int a=f(); int u(){ return L<int>::m; }\n"),
        format!("#include \"sub/s.h\"\n{inside}"),
        format!("#include \"sub/s.h\"\n{}", lib("int u(){ return L<int>::m+sub::Y<int>::m; }\n")),
        // Only an undeclared constant of `lib`, `lib` alone, an ordinary start of it.
        lib("int a=f(); int u(){ return L<int>::k; }\n"),
        lib("int u(){ return L<int>::m; }\n"),
        lib("int w(){ return o; }\n").replace("l.h", "o.h") + REFUSED,
    ];
    for standard in ["c++20", "c++23"] {
        let units: Vec<_> = texts.iter().map(|t| ("g++", standard, t.as_str())).collect();
        let tree = Tree::new("outside", &units);
        fs::create_dir(tree.root.join("lib")).unwrap();
        fs::create_dir(tree.root.join("src/sub")).unwrap();
        let l = "int f(); template<class T> struct L{ static int m, k; }; \
                 template<class T> int L<T>::m=f(); template<class T> int L<T>::k=3;\n";
        fs::write(tree.root.join("lib/l.h"), l).unwrap();
        fs::write(tree.root.join("lib/o.h"), "int f(); inline int o=f();\n").unwrap();
        let s = "int f(); namespace sub{ template<class T> struct Y{ static int m; }; \
                 template<class T> int Y<T>::m=f(); }\n";
        fs::write(tree.root.join("src/sub/s.h"), s).unwrap();
        let summary = tree.count(&[]);
        assert_eq!(numbers(&summary), [6, 5, 1, 0], "{summary}");
        assert_eq!(refused_by(&summary), [4, 1], "{summary}");
        assert_eq!(outside(&summary), 2, "{summary}");
        assert!(summary.contains("(a library?): 33.3 %"), "{summary}");
    }
}

/// `spec/landed/exec/WP-651.md` §4: `starts.jsonl` and `scripts/census-objects.py`
/// call the object of a command by the same string. A unit has that of its first
/// entry.
#[test]
fn the_object_of_a_unit_is_the_one_that_the_script_finds() {
    let tree = Tree::new("objects", &[("g++", "c++20", ALONE); 6]);
    let src = tree.root.join("src").display().to_string();
    let entry = |i: usize, directory: &str, output: &str| {
        format!(
            r#"{{"directory":"{directory}","file":"{src}/u{i}.cpp","arguments":["g++","-std=c++20",{output}"-c","{src}/u{i}.cpp"]}}"#
        )
    };
    let entries = [
        entry(0, &src, r#""-o","o/x.o","#),
        entry(1, &src, r#""-ox.o","#),
        entry(2, &src, ""),
        entry(3, &format!("{src}/./sub//.."), r#""--output=../out//./y z.o","#),
        // One unit by two commands.
        entry(4, &src, r#""-o","first.o","#),
        entry(4, &src, r#""-o","second.o","#),
        // Slip leaves out an entry whose directory is relative.
        entry(5, "src", r#""-o","relative.o","#),
    ];
    fs::create_dir(tree.root.join("src/sub")).unwrap();
    fs::write(tree.root.join("db.json"), format!("[{}]", entries.join(","))).unwrap();
    let summary = tree.count(&[]);
    assert_eq!(numbers(&summary), [5, 0, 5, 0], "{summary}");
    assert!(summary.contains("\n1 units have more than one entry."), "{summary}");
    assert!(summary.contains("1  malformed_entry"), "{summary}");
    let root = tree.root.display().to_string();
    let object = |path: &str| format!("{root}/{path}");
    let mut expected = [
        (0, Some(object("src/o/x.o"))),
        (1, Some(object("src/x.o"))),
        (2, None),
        (3, Some(object("out/y z.o"))),
        (4, Some(object("src/first.o"))),
    ]
    .map(|(i, o)| {
        let o = o.map_or_else(|| "null".to_owned(), |o| format!("\"{o}\""));
        starts_row(&format!("{src}/u{i}.cpp"), &o, [1, 0, 0, 0], "null")
    });
    let mut rows = tree.rows("starts.jsonl");
    rows.sort();
    expected.sort();
    assert_eq!(rows, expected);

    let script = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../scripts/census-objects.py");
    let objects = "import json, os, runpy, sys\n\
                   entries = json.load(open(sys.argv[2]))\n\
                   root = os.path.dirname(sys.argv[2])\n\
                   print(*runpy.run_path(sys.argv[1])['objects_of'](entries, root)[0], sep='\\n')";
    let db = tree.root.join("db.json");
    let mut cmd = proc::tool("python3");
    let out = cmd.args(["-I", "-B", "-c", objects]).arg(&script).arg(&db).output().unwrap();
    let paths =
        ["src/o/x.o", "src/x.o", "out/y z.o", "src/first.o", "src/second.o", "src/relative.o"];
    let paths: String = paths.iter().map(|p| object(p) + "\n").collect();
    assert_eq!(String::from_utf8(out.stdout).unwrap(), paths);

    // No object is there. The unit without an output is in a line of its own.
    let mut cmd = proc::tool("python3");
    cmd.args(["-I", "-B"]).arg(&script).arg("--objects-from").arg(&db);
    let out = cmd.arg("--census").arg(tree.out()).output().unwrap();
    let text = String::from_utf8(out.stdout).unwrap();
    for line in [
        "        6  objects (missing + not readable + read)\n        6  missing\n",
        "        5  units that the census read (the next four lines + both read)\n",
        "        0  lines of `starts.jsonl` that are not understood\n        1  without an object\n",
        "        4  with an object that is missing or not readable\n        0  both read\n",
    ] {
        assert!(text.contains(line), "{text}{}", String::from_utf8_lossy(&out.stderr));
    }
}

/// An entry of the first database and one of the second have the same number, and
/// each has its own directory.
#[test]
fn a_unit_of_a_second_database_has_the_object_of_its_own_entry() {
    let tree = Tree::new("two-databases", &[("g++", "c++20", ALONE); 2]);
    let src = tree.root.join("src").display().to_string();
    let mut options = Vec::new();
    for (i, name) in ["a", "b"].into_iter().enumerate() {
        let directory = tree.root.join(name);
        fs::create_dir(&directory).unwrap();
        let entry = format!(
            r#"[{{"directory":"{}","file":"{src}/u{i}.cpp","arguments":["g++","-std=c++20","-o","x.o","-c","{src}/u{i}.cpp"]}}]"#,
            directory.display()
        );
        let db = directory.join("db.json");
        fs::write(&db, entry).unwrap();
        options.extend(["--db".to_owned(), format!("{name}={}", db.display())]);
    }
    let options: Vec<&str> = options.iter().map(String::as_str).collect();
    let summary = tree.count(&options);
    assert_eq!(numbers(&summary), [2, 0, 2, 0], "{summary}");
    let mut rows = tree.rows("starts.jsonl");
    rows.sort();
    let expected = [(0, "a"), (1, "b")].map(|(i, name)| {
        let object = format!("\"{}\"", tree.root.join(name).join("x.o").display());
        starts_row(&format!("{src}/u{i}.cpp"), &object, [1, 0, 0, 0], "null")
    });
    assert_eq!(rows, expected);
}

/// The rows of the table of first errors, below the line.
#[track_caller]
fn first_errors(name: &str, unit: (&str, &str, &str)) -> String {
    let summary = Tree::new(name, &[unit]).count(&[]);
    let (above, below) = parts(&summary);
    assert_eq!(numbers(above), [1, 0, 0, 1], "{summary}");
    assert!(!above.contains("Widget"), "{summary}");
    below.split("FAILED units by their first error").nth(1).expect(below).to_owned()
}

#[test]
fn a_name_in_an_error_directive_is_below_the_line() {
    let table =
        first_errors("directive", ("g++", "c++20", "#error WidgetEngine needs WidgetConfig\n"));
    assert!(table.contains("1  WidgetEngine needs WidgetConfig"), "{table}");
}

#[test]
fn a_name_in_the_message_of_a_static_assertion_is_below_the_line() {
    let text = "static_assert(sizeof(int)==1, \"WidgetPool holds a Widget\");\n";
    let table = first_errors("assertion", ("g++", "c++20", text));
    assert!(table.contains("WidgetPool holds a Widget"), "{table}");
}

#[test]
fn a_name_in_the_message_of_a_deprecated_function_is_below_the_line() {
    let text = "[[deprecated(\"use WidgetPool\")]] void g(); void h(){ g(); }\n";
    let table = first_errors("deprecated", ("g++ -Werror", "c++20", text));
    assert!(table.contains("use WidgetPool"), "{table}");
}

/// `spec/landed/exec/WP-651.md` §4: no text of the user is above the line. One
/// unusual word is in every place that a row or a message is made from. Another
/// word there gives the same lines.
#[test]
fn no_text_of_the_user_is_above_the_line() {
    let run = |word: &str| {
        // Units that end with an error whose text has the word, with their options.
        let failed = [
            ("", format!("#error {word} needs {word}")),
            ("", format!("#pragma GCC error \"{word}\"")),
            ("", format!("static_assert(false, \"{word}\");")),
            ("", format!("void g()=delete(\"{word}\"); void h(){{ g(); }}")),
            ("", format!("#include <{word}/{word}.h>")),
            ("", format!("import {word};")),
            ("", format!("int x={word};")),
            ("", format!("struct {word}{{ {word}()=delete; }}; {word} x;")),
            ("", format!("constexpr int g(){{ throw \"{word}\"; }} constexpr int {word}=g();")),
            ("", format!("int {word}(int); int x={word}();")),
            ("", format!("void g() __attribute__((unavailable(\"{word}\"))); void h(){{ g(); }}")),
            ("-Werror", format!("#warning {word}")),
            ("-Werror", format!("[[deprecated(\"{word}\")]] void g(); void h(){{ g(); }}")),
            ("-Werror", format!("[[nodiscard(\"{word}\")]] int g(); void h(){{ g(); }}")),
            ("-Werror -Wall", format!("void h(){{ int {word}; }}")),
        ];
        // Units with a start of their own, and entries that are no unit.
        let refused = format!(
            "template<class T> struct {word}{{ static int m, k; }}; int f(); \
             template<class T> int {word}<T>::m=f(); template<class T> int {word}<T>::k=3;"
        );
        let any_case = format!("{refused} int {word}_a=f(); int u(){{ return {word}<int>::m; }}\n");
        let constant = format!("{refused} int {word}_a=f(); int u(){{ return {word}<int>::k; }}\n");
        let tree = Tree::new(&format!("word-{word}"), &[]);
        let prefix = tree.root.join(word).join("usr");
        fake_gcc(&prefix, "13");
        let triple = format!("{}-linux-gnu", std::env::consts::ARCH);
        let install = prefix.join("lib/gcc").join(triple).join("13");
        let install = format!("g++ --gcc-install-dir={}", install.display());
        let toolchain = format!("/opt/{word}/{word}-g++ --gcc-toolchain={}", prefix.display());
        let mut units: Vec<(String, &str)> = failed
            .iter()
            .map(|(options, text)| (format!("g++ {options}").trim_end().to_owned(), text.as_str()))
            .collect();
        units.extend([
            (format!("/opt/{word}/g++"), &*any_case),
            (format!("{word} -D{word}={word} -I{word}"), &*constant),
            (install, &*any_case),
            (toolchain, &*any_case),
            (format!("/opt/{word}/cl"), &*any_case),
            (format!("g++ --{word}"), &*any_case),
            (format!("{word} g++"), &*any_case),
            ("g++".to_owned(), &*any_case),
        ]);
        let src = tree.root.join(word).join("src");
        fs::create_dir_all(&src).unwrap();
        let mut entries = Vec::new();
        for (i, (program, text)) in units.iter().enumerate() {
            let main = src.join(format!("{word}{i}.cpp")).display().to_string();
            fs::write(&main, text).unwrap();
            let object = format!("{word}{i}.o");
            let words = program.split(' ').chain(["-std=c++26", "-o", &object, "-c", &main]);
            let words: Vec<String> = words.map(|w| format!("\"{w}\"")).collect();
            entries.push(format!(
                r#"{{"directory":"{}","file":"{main}","arguments":[{}]}}"#,
                src.display(),
                words.join(",")
            ));
        }
        fs::remove_file(src.join(format!("{word}{}.cpp", units.len() - 1))).unwrap();
        let db = tree.root.join(word).join("db.json");
        fs::write(&db, format!("[{}]", entries.join(",\n"))).unwrap();
        let (status, text) = tree.run(&["--db", &format!("{word}={}", db.display())]);
        assert_eq!(status, 0, "{text}");
        let summary = fs::read_to_string(tree.out().join("summary.txt")).unwrap();
        let (above, below) = parts(&summary);
        // The word did reach every place.
        let rows = tree.rows("failed.jsonl");
        assert_eq!(rows.len(), failed.len(), "{rows:#?}");
        for row in &rows {
            // The place has the word anyhow, in the name of the file.
            let (_, message) =
                row.split_once("\"message\":").unwrap().1.split_once(".cpp:").unwrap();
            assert!(message.contains(word), "{row}");
        }
        for table in [
            "C++ headers that were read",
            "Compilers of the commands",
            "FAILED units by",
            "Entries of the database that are no unit",
            "The undeclared constants",
        ] {
            let rows = below.split(table).nth(1).unwrap_or_else(|| panic!("{table}\n{below}"));
            assert!(rows.split("\n\n").next().unwrap().contains(word), "{table}\n{below}");
        }
        // Neither the lines above, nor the terminal beside the lines below and the path.
        assert!(!above.contains(word), "{above}");
        let terminal = text.replace(below, "");
        let path = tree.out().join("summary.txt").display().to_string();
        assert!(!terminal.replace(&path, "").contains(word), "{terminal}");
        // The time and the memory of a run are its own.
        let (above, run) = above.split_once("\nThis run tried ").unwrap();
        assert_eq!(run.trim_end().lines().count(), 2, "{run}");
        (above.to_owned(), numbers(&summary))
    };
    let (above, counts) = run("Zyzzyva");
    assert_eq!(counts, [19, 4, 0, 15], "{above}");
    assert_eq!(run("Quixotic_Name"), (above, counts));
}

#[test]
fn a_unit_that_gives_no_answer_is_failed_and_not_counted_as_accepted() {
    let of = |text| ("g++", "c++23", text);
    let tree = Tree::new("failed", &[of(REFUSED), of(WRONG), of("int x=y;\n"), of(ORDINARY)]);
    let summary = tree.count(&[]);
    assert_eq!(numbers(&summary), [4, 1, 1, 2], "{summary}");
    assert!(summary.contains("1  '...' file not found"), "{summary}");
    assert!(
        summary.contains("would be refused: 50.0 % of the 2 units that were read"),
        "{summary}"
    );
    assert!(summary.contains("NOT RELIABLE. 2 of 4 units were not read"), "{summary}");
    let rows = tree.rows("failed.jsonl");
    assert_eq!(rows.len(), 2, "{rows:?}");
    for (row, unit, message) in
        [(&rows[0], "u1.cpp", "'missing.h' file not found"), (&rows[1], "u2.cpp", "identifier 'y'")]
    {
        assert!(row.contains(unit) && row.contains("\"class\":\""), "{row}");
        assert!(row.split("\"message\":").nth(1).unwrap().contains(message), "{row}");
    }

    // Killed for its time: more than 100 s of constant evaluation (measured),
    // and one second for it.
    let slow = format!(
        "{REFUSED}template<int N> constexpr int g(){{ int s=0; for(int i=0;i<900000;++i) s^=i; \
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
    let tree = Tree::new("crashed", &[of(REFUSED), of(ORDINARY)]);
    // 2^62 bytes: no address space has room for this stack, so on no machine
    // does a parse begin.
    let summary = tree.count(&["--worker-stack", "4294967296G"]);
    assert_eq!(numbers(&summary), [2, 0, 0, 2], "{summary}");
    assert!(summary.contains("2  the parser ended without an answer"), "{summary}");
    // A crash is tried once more, which is one unit.
    assert!(summary.contains("This run tried 2 unit(s), with 4 process(es)"), "{summary}");
    assert_eq!(numbers(&tree.count(&[])), [2, 1, 1, 0]);
}

#[test]
fn a_second_run_reads_only_what_is_not_counted() {
    let of = |text| ("g++", "c++23", text);
    let tree = Tree::new("resume", &[of(REFUSED), of(WRONG), of(ORDINARY), of(NOTHING)]);
    let first = tree.count(&["--limit", "2"]);
    assert_eq!(numbers(&first)[0], 2, "{first}");
    assert!(first.contains("This run tried 2 unit(s)"), "{first}");
    let all = tree.count(&[]);
    assert_eq!(numbers(&all), [4, 1, 2, 1], "{all}");
    assert!(all.contains("This run tried 2 unit(s)"), "{all}");
    let rows = tree.rows("units.jsonl");
    // Only the unit that failed is left, and nothing is counted twice.
    let again = tree.count(&[]);
    assert_eq!(numbers(&again), [4, 1, 2, 1], "{again}");
    assert!(again.contains("This run tried 1 unit(s)"), "{again}");
    assert_eq!(tree.rows("units.jsonl"), rows);
    // The missing header is there. The change of a unit that was read is not seen.
    fs::write(tree.root.join("src/missing.h"), REFUSED).unwrap();
    fs::write(tree.root.join("src/u3.cpp"), REFUSED).unwrap();
    let repaired = tree.count(&[]);
    assert_eq!(numbers(&repaired), [4, 2, 2, 0], "{repaired}");
    assert!(repaired.contains("This run tried 1 unit(s)"), "{repaired}");
    let again = tree.count(&[]);
    assert_eq!(numbers(&again), [4, 2, 2, 0], "{again}");
    assert!(again.contains("This run tried 0 unit(s)"), "{again}");
    // A damaged or missing answer is none.
    let units: Vec<PathBuf> = files(&tree.out().join("units")).into_iter().map(|f| f.0).collect();
    assert_eq!(units.len(), 4);
    for unit in &units[1..] {
        fs::write(unit, "x").unwrap();
    }
    fs::remove_file(&units[0]).unwrap();
    let last = tree.count(&[]);
    assert_eq!(numbers(&last), [4, 3, 1, 0], "{last}");
    assert!(last.contains("This run tried 4 unit(s)"), "{last}");
}

#[test]
fn an_unknown_driver_is_read_and_a_command_that_is_none_is_named() {
    let tree = Tree::new(
        "drivers",
        &[
            ("/opt/x/bin/our-driver", "c++23", REFUSED),
            ("clang++-19", "c++23", ORDINARY),
            ("wrapper g++", "c++23", REFUSED),
            ("cl", "c++23", REFUSED),
            ("g++ -no-such-flag", "c++23", REFUSED),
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
    let tree = Tree::new("errors", &[("g++", "c++23", REFUSED)]);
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

/// Two runs in one directory would each remove what the other has written.
#[test]
fn a_second_run_in_a_directory_that_is_in_use_is_refused() {
    let tree = Tree::of_one("in-use", 1, REFUSED);
    fs::create_dir(tree.out()).unwrap();
    let store = Store::open(&tree.out().join("store"), Access::Exclusive).unwrap();
    let (status, text) = tree.run(&[]);
    assert_eq!(status, 3, "{text}");
    assert!(!tree.out().join("summary.txt").exists(), "{text}");
    drop(store);
    assert_eq!(numbers(&tree.count(&[])), [1, 1, 0, 0]);
}

#[test]
fn an_entry_whose_file_is_missing_is_counted_and_named() {
    let tree = Tree::of_one("missing", 2, "int x;\n");
    fs::remove_file(tree.root.join("src/u1.cpp")).unwrap();
    let summary = tree.count(&[]);
    assert_eq!(numbers(&summary), [1, 0, 1, 0], "{summary}");
    assert!(summary.contains("1  entries LEFT OUT"), "{summary}");
    assert!(summary.contains("1  missing_file: g++"), "{summary}");
}

#[test]
fn one_unit_of_twenty_that_was_not_read_is_warned_about() {
    let tree = Tree::of_one("share", 20, "int x;\n");
    fs::remove_file(tree.root.join("src/u0.cpp")).unwrap();
    let summary = tree.count(&["-j", "4"]);
    assert!(summary.contains("NOT RELIABLE. 1 of 20 units"), "{summary}");
}

#[test]
fn a_unit_over_the_memory_limit_is_named_so() {
    // Long enough for its memory to be looked at.
    let slow = "template<int N> constexpr int g(){ int s=0;
for(int i=0;i<900000;++i) s^=i; return s+N; }
template<int N> struct S{ static constexpr int v=g<N>()+S<N-1>::v; };
template<> struct S<0>{ static constexpr int v=0; }; int x=S<500>::v;
";
    let tree = Tree::of_one("memory", 1, slow);
    let summary = tree.count(&["-j", "1", "--observer-memory", "1M"]);
    assert_eq!(numbers(&summary), [1, 0, 0, 1], "{summary}");
    assert!(summary.contains("1  killed: the memory limit"), "{summary}");
}

#[test]
fn it_reads_as_many_units_at_once_as_the_options_and_the_job_server_allow() {
    let tree = Tree::of_one("jobs", 24, "int x;\n");
    let fifo = tree.root.join("fifo");
    assert!(proc::tool("mkfifo").arg(&fifo).status().unwrap().success());
    // No token in the pipe: only the one that every process has.
    let server = format!("-j --jobserver-auth=fifo:{}", fifo.display());
    for (flags, at_once, warned) in
        [("", 3, false), (server.as_str(), 1, false), ("-j --jobserver-auth=3,4", 1, true)]
    {
        let (status, text) = tree.run_under(&[("MAKEFLAGS", flags)], &["-j", "3"]);
        assert_eq!(status, 0, "{text}");
        assert!(text.contains(&format!("at most {at_once} at once")), "{flags}: {text}");
        assert_eq!(
            text.contains("cannot use the jobserver `--jobserver-auth=3,4`"),
            warned,
            "{flags}: {text}"
        );
        fs::remove_dir_all(tree.out()).unwrap();
    }
}

#[test]
fn the_kinds_after_the_twentieth_are_counted_in_one_line() {
    let programs: Vec<String> = (0..22).map(|i| format!("g++ -no-such-flag{i}")).collect();
    let mut units: Vec<_> = programs.iter().map(|p| (p.as_str(), "c++20", "int x;\n")).collect();
    units.push(("g++", "c++20", "int x;\n"));
    let summary = Tree::new("rest", &units).count(&[]);
    assert!(summary.contains("2  2 other kinds"), "{summary}");
}

/// The numbers add up to the entries of the database, and a selection is said.
#[test]
fn merged_entries_and_a_selection_are_said() {
    let tree = Tree::new(
        "entries",
        &[
            ("g++", "c++20", REFUSED),
            ("g++", "c++20", ORDINARY),
            ("g++ -no-such-flag", "c++20", REFUSED),
            ("g++ -E", "c++20", REFUSED),
        ],
    );
    let db = fs::read_to_string(tree.root.join("db.json")).unwrap();
    let entries = db.trim_start_matches('[').trim_end_matches(']');
    let other: Vec<String> =
        entries.lines().map(|l| l.replace("\"-c\"", "\"-o\", \"other.o\", \"-c\"")).collect();
    let both = format!("[{entries},\n{}]", other[0].trim_end_matches(','));
    fs::write(tree.root.join("db.json"), both).unwrap();

    let line = "The database has 5 entries: 2 units, 1 more that differ from one of these only\n\
                in the output, 1 that are no compilation and 1 LEFT OUT.\n\
                1 units have more than one entry. `starts.jsonl` names the object of the first.";
    let selected = tree.count(&["--limit", "1"]);
    assert_eq!(numbers(&selected)[0], 1, "{selected}");
    assert!(selected.contains("WARNING: only 1 of the 2 units"), "{selected}");
    assert!(selected.contains(line), "{selected}");
    let all = tree.count(&[]);
    assert_eq!(numbers(&all), [2, 1, 1, 0], "{all}");
    assert!(all.contains(line) && !all.contains("were selected"), "{all}");
    // The program names itself, and no commit that it may not come from.
    let program = tree.rows("tool")[1].clone();
    assert_eq!(program.len(), 64, "{program}");
    let line = format!("BLAKE3 digest\n{program}\nand does not know the commit");
    assert!(all.contains(&line), "{all}");
}

/// A GCC installation below `prefix`, as far as the front end asks: its one
/// header `<starts>` begins a variable.
fn fake_gcc(prefix: &Path, version: &str) {
    let triple = format!("{}-linux-gnu", std::env::consts::ARCH);
    let install = prefix.join("lib/gcc").join(triple).join(version);
    fs::create_dir_all(&install).unwrap();
    fs::write(install.join("crtbegin.o"), "").unwrap();
    let headers = prefix.join("include/c++").join(version);
    fs::create_dir_all(&headers).unwrap();
    fs::write(headers.join("starts"), "int f(); static int in_library=f();\n").unwrap();
}

/// A copy of the program `from`, and its name.
fn copied(from: &Path, to: &Path) -> String {
    fs::copy(from, to).unwrap();
    to.display().to_string()
}

/// The headers are those of the GCC that the front end selects for a command.
/// They are named for each group of units, with a warning when the command's
/// own compiler may take others.
#[test]
fn the_headers_are_named_and_a_compiler_that_may_take_others_is_warned_about() {
    let gcc = std::env::split_paths(&std::env::var_os("PATH").unwrap())
        .map(|dir| dir.join("g++"))
        .find(|p| p.is_file())
        .and_then(|p| fs::canonicalize(p).ok())
        .unwrap();
    let name = gcc.file_name().unwrap().to_str().unwrap();
    let version = name.rsplit('-').next().unwrap();
    assert!(version.parse::<u32>().is_ok(), "a GCC whose name has its version: {name}");
    let root = case_scratch::Scratch::in_test_root_or_temp("slip-census-gcc")
        .unwrap()
        .canonicalized()
        .unwrap();
    // Two prefixes `<root>/<n>/usr`, each with the compiler. The second has a
    // newer installation beside that of the compiler.
    let mut programs = Vec::new();
    for (i, versions) in [vec![version], vec![version, "99"]].into_iter().enumerate() {
        let prefix = root.join(i.to_string()).join("usr");
        for version in versions {
            fake_gcc(&prefix, version);
        }
        fs::create_dir(prefix.join("bin")).unwrap();
        programs.push(copied(&gcc, &prefix.join("bin").join(name)));
    }
    // A compiler whose name has no version, and a clang of another prefix that
    // has a GCC.
    let unversioned = ["0", "1"].map(|i| copied(&gcc, &root.join(i).join("usr/bin/g++")));
    let clang = copied(oracle::oracle().as_command_word(), &root.join("1/usr/bin/clang++-19"));
    let script = root.join("g++");
    fs::write(&script, "#!/bin/sh\nexec g++ \"$@\"\n").unwrap();
    let mode = fs::metadata(&gcc).unwrap().permissions();
    fs::set_permissions(&script, mode).unwrap();

    let triple = format!("{}-linux-gnu", std::env::consts::ARCH);
    let sysroot = |i: usize| format!("--sysroot={}", root.join(i.to_string()).display());
    let toolchain =
        |i: usize| format!("--gcc-toolchain={}", root.join(i.to_string()).join("usr").display());
    let install = |i: usize, version: &str| {
        let dir = root.join(i.to_string()).join("usr/lib/gcc").join(&triple).join(version);
        format!("--gcc-install-dir={}", dir.display())
    };
    let headers = |i: usize, version: &str| {
        root.join(i.to_string()).join("usr/include/c++").join(version).display().to_string()
    };
    let (first, second) = (&programs[0], &programs[1]);
    let starts = "#include <starts>\n#include \"d.h\"\nint u(){ return X<int>::m; }\n";
    let script = script.display();
    let other = Some("may take another GCC");
    for standard in ["c++20", "c++23"] {
        for (program, read, why) in [
            // The installation of the program itself, also beside a newer one of
            // the same prefix and with the sysroot of another prefix. It is what
            // g++ 14 takes too: with `--sysroot=<empty directory>` it keeps
            // `/usr/include/c++/14`. Until WP-802 the front end took the newer one
            // and the one of the sysroot, with a warning (Kiln WP-5681, by reading).
            (format!("{first} {}", sysroot(0)), headers(0, version), None),
            (format!("{second} {}", sysroot(1)), headers(1, version), None),
            (format!("{second} {}", sysroot(0)), headers(1, version), None),
            (format!("{script} {}", sysroot(0)), headers(0, version), Some("not known as a GCC")),
            (format!("/no/g++ {}", sysroot(0)), headers(0, version), Some("no such program")),
            // A clang takes the GCC that the front end takes.
            (format!("clang++-19 {}", sysroot(1)), headers(1, "99"), None),
            (format!("{clang} {}", sysroot(0)), headers(0, version), None),
            // What the command names. `--gcc-toolchain` takes the newest one.
            (format!("{first} {}", toolchain(0)), headers(0, version), None),
            (format!("{second} {}", toolchain(1)), headers(1, "99"), other),
            (format!("{} {}", unversioned[0], toolchain(0)), headers(0, version), None),
            (format!("{} {}", unversioned[1], toolchain(1)), headers(1, "99"), other),
            (format!("{} {}", unversioned[1], install(1, version)), headers(1, version), None),
            (format!("{second} {}", install(1, version)), headers(1, version), None),
            (format!("{script} {}", install(1, version)), headers(1, version), None),
            (format!("/no/g++ {}", install(1, version)), headers(1, version), None),
            (format!("clang++-19 {}", install(0, version)), headers(0, version), None),
        ] {
            let tree = Tree::new("headers", &[(&program, standard, starts)]);
            let summary = tree.count(&[]);
            assert_eq!(numbers(&summary), [1, 1, 0, 0], "{program}: {summary}");
            assert!(summary.contains(&format!("        1  {read}\n")), "{program}: {summary}");
            let warned = summary.contains("WARNING: the compiler of 1 units may");
            assert_eq!(warned, why.is_some(), "{program}: {summary}");
            if let Some(why) = why {
                let row = format!("        1  {}: {why}", program.split(' ').next().unwrap());
                assert!(summary.contains(&row), "{program}: {summary}");
                assert!(summary.contains(&format!("; read: {read}\n")), "{summary}");
            }
        }
    }

    // Clang looks below its own prefix first, and the front end does not.
    let tree = Tree::new("clang-prefix", &[(&clang, "c++23", REFUSED)]);
    let summary = tree.count(&[]);
    assert!(summary.contains("WARNING: the compiler of 1 units may"), "{summary}");
    assert!(summary.contains(&format!("1  {clang}: may take another GCC; read: /")), "{summary}");

    // Two GCCs in one database, and a unit that wants no library.
    let tree = Tree::new(
        "two-gccs",
        &[
            (&format!("{first} {}", install(0, version)), "c++23", starts),
            (&format!("{second} {}", install(1, version)), "c++23", starts),
            (&format!("{script} {}", install(1, version)), "c++26", starts),
            (&format!("{script} -nostdinc++"), "c++23", REFUSED),
        ],
    );
    let summary = tree.count(&[]);
    assert_eq!(numbers(&summary), [4, 4, 0, 0], "{summary}");
    for row in [
        format!("1  {}\n", headers(0, version)),
        format!("2  {}\n", headers(1, version)),
        "1  none found, or none wanted\n".to_owned(),
    ] {
        assert!(summary.contains(&row), "{row}: {summary}");
    }
    assert!(!summary.contains("the compiler of"), "{summary}");
}
