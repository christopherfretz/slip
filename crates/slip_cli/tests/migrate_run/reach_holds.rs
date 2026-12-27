//! WP-819 (`docs/wp/WP-819.md`), a TRIAL behind `SLIP_TRIAL_REACH_HOLDS=1`.
//! When a class stays, the free functions that are found only through it are
//! proposed to stay with it, and never the other way round. The judge decides
//! about the image as before (`spec/migrate.md` §2.2, kind 7, and §9). Each
//! program here runs with the switch off and on, and both ends are on record.
//! It returns 0 from the sources and from each published image, with Clang 19,
//! GCC 14, and GCC 13 where it is installed.
use super::wp463_ladders::{report, rows};
use super::wp636_stays::{control, gccs, same_value};
use super::*;

const STANDARDS: [&str; 2] = ["c++20", "c++23"];
const SWITCH: &str = "SLIP_TRIAL_REACH_HOLDS";

struct Ran {
    root: case_scratch::Scratch,
    summary: Value,
    out: String,
}

/// What a run ends with.
#[derive(Debug, PartialEq)]
struct End<'a> {
    stop: &'a str,
    stayers: Vec<&'a str>,
    movers: u64,
    plans: usize,
    judgments: u64,
}

fn name(unit: &Value) -> &str {
    get_str(unit, "name").unwrap()
}

impl Ran {
    /// The units of the run's own files that stay, by name.
    fn stayers(&self) -> Vec<&str> {
        let census = get_field(&self.summary, "stayer_census").unwrap();
        let mut names: Vec<_> = rows(census, "rows").iter().map(name).collect();
        names.sort_unstable();
        names
    }

    fn end(&self) -> End<'_> {
        let census = get_field(&self.summary, "stayer_census").unwrap();
        End {
            stop: get_str(&self.summary, "stop_reason").unwrap(),
            stayers: self.stayers(),
            movers: get_u64(census, "movers").unwrap(),
            plans: 1 + rows(report(&self.summary), "replans").len(),
            judgments: get_u64(report(&self.summary), "judge_rounds").unwrap(),
        }
    }

    /// Each unit that the trial holds, with the classes it is found through, as
    /// `plan: unit < classes`. A stay before the first plan has the plan 1.
    fn reached(&self) -> Vec<String> {
        let mut plan = 1;
        let mut held = Vec::new();
        for stay in rows(control(&self.summary), "stays") {
            plan += usize::from(stay.get("unpublished").is_some());
            for unit in rows(stay, "units") {
                if get_str(unit, "reason") != Some("reach") {
                    assert!(unit.get("from").is_none(), "{unit:?}");
                    continue;
                }
                let from: Vec<_> = rows(unit, "from").iter().filter_map(Value::as_str).collect();
                held.push(format!("{plan}: {} < {}", name(unit), from.join(", ")));
            }
        }
        held.sort_unstable();
        held
    }

    /// Why the census says that a unit stays.
    fn cause(&self, unit: &str) -> Option<&str> {
        let census = get_field(&self.summary, "stayer_census").unwrap();
        let row = rows(census, "rows").iter().find(|row| name(row) == unit);
        get_str(row.unwrap_or_else(|| panic!("{unit}: {census:?}")), "cause")
    }

    /// How many units the census counts as kept for `reach`.
    fn pinned_by_reach(&self) -> Option<u64> {
        let census = get_field(&self.summary, "stayer_census").unwrap();
        get_u64(get_field(census, "pinned_by_class").unwrap(), "reach")
    }

    fn patch(&self) -> String {
        fs::read_to_string(self.root.join("final.patch")).unwrap_or_default()
    }
}

fn units<'a>(files: &[(&'a str, &str)]) -> Vec<&'a str> {
    let names = files.iter().map(|f| f.0);
    names.filter(|name| Path::new(name).extension().is_some_and(|e| e == "cpp")).collect()
}

/// One run of the engine from `llvm` to `mason`, with the switch off or on. The
/// files below `dep/` are read-only.
fn run(tag: &str, files: &[(&str, &str)], policy: &str, on: bool, standard: &str) -> Ran {
    run_with(tag, files, policy, on.then_some("1"), true, standard)
}

/// A run with the variable at `switch`, by the judged engine if `judged`.
fn run_with(
    tag: &str,
    files: &[(&str, &str)],
    policy: &str,
    switch: Option<&str>,
    judged: bool,
    standard: &str,
) -> Ran {
    let value = switch.unwrap_or("unset");
    let root = test_root(&format!("reach-holds-{tag}-{standard}-{value}-{judged}"));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let units = units(files);
    let cdb = write_cdb_standard(&src, oracle::oracle().as_command_word(), &units, standard);
    fs::write(root.join("policy"), policy).unwrap();
    let mut command = proc::program(slip_bin());
    command.args(["migrate", "run", "--from", "llvm", "--to", "mason", "-j", "1"]);
    command.arg("--closed-world");
    if judged {
        command.args(["--judged-control", "--judge-rounds", "40"]);
    }
    for (flag, path) in [
        ("--db", cdb),
        ("--owned", src.clone()),
        ("--readonly", src.join("dep")),
        ("--policy", root.join("policy")),
        ("--store", root.join("store")),
        ("--summary", root.join("summary.json")),
        ("--relative-to", src),
        ("--patch", root.join("final.patch")),
    ] {
        command.arg(flag).arg(path);
    }
    command.env("SLIP_HARNESS", "1").env_remove("SLIP_REQUAL_CENSUS").env_remove(SWITCH);
    if let Some(value) = switch {
        command.env(SWITCH, value);
    }
    let out = command.output().unwrap();
    let said = String::from_utf8_lossy(&out.stdout).into_owned();
    assert_eq!(out.status.code(), Some(0), "{said}\n{}", String::from_utf8_lossy(&out.stderr));
    let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
    same_value(standard, &root, &summary, 0);
    Ran { root, summary, out: said }
}

/// Sources that no run may write: they build with every compiler, and the
/// program returns another value.
fn is_wrong(tag: &str, files: &[(&str, &str)]) {
    let root = test_root(&format!("reach-holds-wrong-{tag}"));
    fs::create_dir(root.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(root.join(path), text).unwrap();
    }
    let units: Vec<_> = units(files).iter().map(|name| root.join(name)).collect();
    for mut compiler in [oracle::oracle().link()].into_iter().chain(gccs()) {
        compiler.args(["-std=c++20", "-w", "-I"]).arg(&*root).args(&units);
        let out = compiler.arg("-o").arg(root.join("prog")).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let code = proc::program(root.join("prog")).status().unwrap().code();
        assert_eq!(code, Some(1), "{compiler:?}");
    }
}

const NUM: &str = "#pragma once
namespace llvm {
class Num;
inline Num operator-(Num);
int hash_value(const Num &);
class Num {
  int v;
public:
  explicit Num(int x) : v(x) {}
  int get() const { return v; }
  void flip() { v = -v; }
  Num abs() const { if (v < 0) return -(*this); return *this; }
  friend int hash_value(const Num &);
};
inline Num operator-(Num n) { n.flip(); return n; }
inline int other(int x) { return x + 1; }
}
";
const NUM_A: &str = "#include \"num.h\"
int llvm::hash_value(const Num &n) { return n.v * 31; }
int a() { return hash_value(llvm::Num(2)); }
";
const NUM_B: &str = "#include \"num.h\"
int b() { return llvm::Num(-llvm::Num(3)).get() + llvm::other(1); }
";
const NUM_C: &str = "#include \"num.h\"
int a();
int b();
int main() { return a() == 62 && b() == -1 && llvm::Num(-4).abs().get() == 4 ? 0 : 1; }
";
/// The macro names another class in the destination, so the judge keeps the one
/// function that expands it.
const SIZE: &str = "#pragma once
namespace llvm { struct B { char c[4]; }; }
namespace mason { struct B { char c[5]; }; }
#define SIZE() int(sizeof(B))
";
const SIZED_A: &str = "#include \"num.h\"
#include \"dep/size.h\"
int llvm::hash_value(const Num &n) { return n.v * 31 + SIZE() - 4; }
int a() { return hash_value(llvm::Num(2)); }
";
const HASH: &str = "llvm::hash_value(const llvm::Num &)";
const MINUS: &str = "llvm::operator-(llvm::Num)";
const OTHER: &str = "llvm::other(int)";
const STAY_HASH: &str = "stay llvm::hash_value(const llvm::Num &)\n";

/// The class with a conversion to `int`: a call that no longer finds the
/// operator builds with the built-in one, and has another value.
fn silent() -> String {
    let explicit = "  explicit Num(int x) : v(x) {}\n";
    NUM.replace(explicit, "  Num(int x) : v(x) {}\n  operator int() const { return 7; }\n")
}

/// The policy keeps the friend function, and the friend tie the class. The
/// class's operator then stays in the first plan. On main it moves, `-(*this)`
/// has no operator, and after the judge's stay no unit of the run moves.
#[test]
fn wp819_the_operator_of_a_class_that_stays_stays_with_it() {
    for (tag, num) in [("num", NUM.to_owned()), ("silent", silent())] {
        let files = [("num.h", &*num), ("a.cpp", NUM_A), ("b.cpp", NUM_B), ("c.cpp", NUM_C)];
        for standard in STANDARDS {
            let on = run(tag, &files, STAY_HASH, true, standard);
            let stayers = vec!["llvm::Num", HASH, MINUS];
            let end = End { stop: "refusal_free", stayers, movers: 1, plans: 1, judgments: 1 };
            assert_eq!(on.end(), end, "{tag}: {}", on.out);
            assert_eq!(on.reached(), [format!("1: {MINUS} < llvm::Num")]);
            let line =
                format!("stays {MINUS}: reach\nfound only through what stays: 1 stay, 2 fold");
            assert!(on.out.contains(&line), "{}", on.out);
            assert!(on.patch().contains("+namespace mason"), "{}", on.patch());

            let off = run(tag, &files, STAY_HASH, false, standard);
            let stayers = vec!["llvm::Num", HASH, MINUS, OTHER];
            let end = End { stop: "base_verified", stayers, movers: 0, plans: 2, judgments: 2 };
            assert_eq!(off.end(), end, "{tag}: {}", off.out);
            assert!(!off.out.contains(": reach\n") && off.reached().is_empty(), "{}", off.out);
            assert!(!off.out.contains("found only through"), "{}", off.out);
            let error = if tag == "num" { "unary expression" } else { "finding: Changed" };
            assert!(off.out.contains(error), "{}", off.out);
        }
    }
}

/// Nothing stays, so nothing is held: all four move. The report still says that
/// the trial ran.
#[test]
fn wp819_nothing_is_held_when_no_class_stays() {
    let files = [("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", NUM_B), ("c.cpp", NUM_C)];
    for on in [false, true] {
        let ran = run("free", &files, "", on, "c++20");
        let end = End { stop: "refusal_free", stayers: vec![], movers: 4, plans: 1, judgments: 1 };
        assert_eq!(ran.end(), end, "{}", ran.out);
        assert_eq!(ran.out.contains("found only through what stays: 0 stay, 1 fold(s)"), on);
    }
}

/// What the runs of the silent program must never write.
#[test]
fn wp819_the_operator_moved_alone_gives_another_value() {
    let old = silent();
    let (minus, rest) = old.split_once("inline Num operator-(Num n)").unwrap();
    let minus = minus.replacen("inline Num operator-(Num);\n", "", 1);
    let num = format!(
        "{minus}}}\nnamespace mason {{\nusing llvm::Num;\ninline Num operator-(Num n){rest}"
    );
    let b = NUM_B.replace("llvm::other", "mason::other");
    is_wrong("num", &[("num.h", &*num), ("a.cpp", NUM_A), ("b.cpp", &*b), ("c.cpp", NUM_C)]);
}

/// The judge keeps ONE function. The fold adds the class by the friend tie, and the operator is
/// held in that same plan. On main it takes one more rejected image, and then
/// nothing moves.
#[test]
fn wp819_what_the_ties_of_a_judged_stay_add_holds_its_functions_in_the_same_plan() {
    for (tag, num) in [("judged", NUM.to_owned()), ("judged-silent", silent())] {
        let files = [
            ("dep/size.h", SIZE),
            ("num.h", &*num),
            ("a.cpp", SIZED_A),
            ("b.cpp", NUM_B),
            ("c.cpp", NUM_C),
        ];
        for standard in STANDARDS {
            let on = run(tag, &files, "", true, standard);
            let stayers = vec!["llvm::Num", HASH, MINUS];
            let end = End { stop: "refusal_free", stayers, movers: 1, plans: 2, judgments: 2 };
            assert_eq!(on.end(), end, "{tag}: {}", on.out);
            assert_eq!(on.reached(), [format!("2: {MINUS} < llvm::Num")]);
            let line = format!("stays {HASH}: finding\nstays {MINUS}: reach\nfound only through");
            assert!(on.out.contains(&line), "{}", on.out);

            let off = run(tag, &files, "", false, standard);
            let stayers = vec!["llvm::Num", HASH, MINUS, OTHER];
            let end = End { stop: "base_verified", stayers, movers: 0, plans: 3, judgments: 3 };
            assert_eq!(off.end(), end, "{tag}: {}", off.out);
        }
    }
}

/// The held operator is a friend of a second class, so the fold keeps that one
/// too, and the function found only through it joins in a further fold of the
/// same plan: the first one, or the one after a judged stay.
#[test]
fn wp819_the_ties_of_a_held_function_are_followed_until_nothing_joins() {
    let minus = "inline Num operator-(Num n) { n.flip(); return n; }\n";
    let log = "class Log {
  int n = 0;
public:
  int get() const { return n; }
  friend Num operator-(Num);
  friend Log &operator<<(Log &, int);
};
inline Num operator-(Num n) { Log l; l.n = 1; n.flip(); return n; }
inline Log &operator<<(Log &l, int x) { l.n += x; return l; }
inline int read(const Log &l) { return l.get(); }
";
    let num = NUM.replace(minus, log);
    let b = "#include \"num.h\"
int b() {
  llvm::Log l;
  l << 3;
  return (-llvm::Num(read(l))).get() + llvm::other(1);
}
";
    let (shift, read) = ("llvm::operator<<(llvm::Log &, int)", "llvm::read(const llvm::Log &)");
    for (tag, a, policy, plan) in [("chain", NUM_A, STAY_HASH, 1), ("judged-chain", SIZED_A, "", 2)]
    {
        let files =
            [("dep/size.h", SIZE), ("num.h", &*num), ("a.cpp", a), ("b.cpp", b), ("c.cpp", NUM_C)];
        for standard in STANDARDS {
            let on = run(tag, &files, policy, true, standard);
            let stayers = vec!["llvm::Log", "llvm::Num", HASH, MINUS, shift, read];
            let (plans, judgments) = (plan, plan as u64);
            let end = End { stop: "refusal_free", stayers, movers: 1, plans, judgments };
            assert_eq!(on.end(), end, "{tag}: {}", on.out);
            let held =
                [format!("{plan}: {MINUS} < llvm::Num"), format!("{plan}: {read} < llvm::Log")];
            assert_eq!(on.reached(), held);
            assert!(on.out.contains(": 2 stay, 3 fold(s)"), "{}", on.out);

            let off = run(tag, &files, policy, false, standard);
            let end = off.end();
            assert_eq!((end.stop, end.movers, end.plans), ("base_verified", 0, plan + 1));
        }
    }
}

/// Twelve operators in two readers, and a friend function that the policy
/// keeps. On main none of the 16 units moves.
#[test]
fn wp819_twelve_operators_stay_with_their_class() {
    let mut vec = "#pragma once
struct Out { int sum = 0; };
namespace llvm {
class Vec {
  int v;
public:
  explicit Vec(int x) : v(x) {}
  int get() const { return v; }
  friend int hash_value(const Vec &);
};
int hash_value(const Vec &);
"
    .to_owned();
    let mut stayers = vec!["llvm::Vec".to_owned(), "llvm::hash_value(const llvm::Vec &)".into()];
    for op in ["+", "-", "*", "/", "%", "&", "|", "==", "!=", "<", ">"] {
        let (result, made) = match op {
            "==" | "!=" | "<" | ">" => ("bool", ""),
            _ => ("Vec", "Vec"),
        };
        writeln!(
            vec,
            "inline {result} operator{op}(const Vec &a, const Vec &b) \
             {{ return {made}(a.get() {op} b.get()); }}"
        )
        .unwrap();
        stayers.push(format!("llvm::operator{op}(const llvm::Vec &, const llvm::Vec &)"));
    }
    stayers.push("llvm::operator<<(Out &, const llvm::Vec &)".into());
    stayers.sort_unstable();
    vec += "inline Out &operator<<(Out &o, const Vec &a) { o.sum += a.get(); return o; }
struct Free { int n = 1; };
inline int other(Free f) { return f.n; }
}
";
    let used = "() {
  llvm::Vec a(12), b(5);
  Out out;
  out << a + b << a - b << a * b << a / b << a % b << (a & b) << (a | b);
  return out.sum + (a == b) + (a != b) + (a < b) + (a > b) + other(llvm::Free{});
}
";
    let a = format!(
        "#include \"vec.h\"\nint llvm::hash_value(const Vec &a) {{ return a.v; }}\nint a{used}"
    );
    let b = format!("#include \"vec.h\"\nint b{used}");
    let main = "#include \"vec.h\"
int a();
int b();
int main() { return a() == 108 && b() == 108 && hash_value(llvm::Vec(3)) == 3 ? 0 : 1; }
";
    let files = [("vec.h", &*vec), ("a.cpp", &a), ("b.cpp", &b), ("m.cpp", main)];
    let policy = "stay llvm::hash_value(const llvm::Vec &)\n";
    for standard in STANDARDS {
        let on = run("twelve", &files, policy, true, standard);
        let end = on.end();
        assert_eq!((end.stop, end.movers), ("refusal_free", 2), "{}", on.out);
        assert_eq!(end.stayers, stayers);
        assert_eq!(on.reached().len(), 12);
        // The bars are 2 plans and 5 judgments.
        assert_eq!((end.plans, end.judgments), (1, 1));

        let off = run("twelve", &files, policy, false, standard);
        let end = off.end();
        assert_eq!((end.stop, end.movers, end.stayers.len()), ("base_verified", 0, 16));
        assert_eq!((end.plans, end.judgments), (2, 2), "{}", off.out);
    }
}

const PRINT: &str = "#pragma once
namespace printer {
struct Any { template <class T> Any(const T &) {} };
inline int PrintTo(Any) { return 1; }
template <class T> int print(const T &v) { return PrintTo(v); }
}
";
const PRINT_MAIN: &str = "#include \"dep/print.h\"
#include \"h.h\"
int main() { return printer::print(llvm::Holder{}) * 10 + other(llvm::Free{}) == 52 ? 0 : 1; }
";

/// Only a template of a read-only header calls `PrintTo`, by the class that the
/// policy keeps. Without it the header's fallback prints.
#[test]
fn wp819_a_function_that_a_read_only_template_finds_stays_with_its_class() {
    let h = "#pragma once
namespace llvm {
struct Holder { int n = 5; };
inline int PrintTo(const Holder &h) { return h.n; }
struct Free { int n = 2; };
inline int other(const Free &f) { return f.n; }
}
";
    let files = [("dep/print.h", PRINT), ("h.h", h), ("m.cpp", PRINT_MAIN)];
    let print = "llvm::PrintTo(const llvm::Holder &)";
    for standard in STANDARDS {
        let on = run("print", &files, "stay llvm::Holder\n", true, standard);
        let stayers = vec!["llvm::Holder", print];
        let end = End { stop: "refusal_free", stayers, movers: 2, plans: 1, judgments: 1 };
        assert_eq!(on.end(), end, "{}", on.out);
        assert_eq!(on.reached(), [format!("1: {print} < llvm::Holder")]);

        // The judge refuses the image below, and then nothing moves.
        let off = run("print", &files, "stay llvm::Holder\n", false, standard);
        let stayers = vec!["llvm::Free", "llvm::Holder", print, "llvm::other(const llvm::Free &)"];
        let end = End { stop: "base_verified", stayers, movers: 0, plans: 2, judgments: 2 };
        assert_eq!(off.end(), end, "{}", off.out);
        assert!(off.out.contains("finding: DerivedChanged"), "{}", off.out);
    }
    let moved = "#pragma once
namespace llvm { struct Holder { int n = 5; }; }
namespace mason {
inline int PrintTo(const llvm::Holder &h) { return h.n; }
struct Free { int n = 2; };
inline int other(const Free &f) { return f.n; }
}
";
    let main = PRINT_MAIN.replace("llvm::Free", "mason::Free");
    is_wrong("print", &[("dep/print.h", PRINT), ("h.h", moved), ("m.cpp", &main)]);
}

/// A function that stays takes no class with it. Where its call is qualified
/// the class and the three operators move. Where only the class finds it, the
/// judge refuses that image, and keeps what the reader reads.
#[test]
fn wp819_a_function_that_stays_does_not_hold_its_class() {
    let member = |i| format!("  int m{i}() const {{ return v + {i}; }}\n");
    let members: String = (0..9).map(member).collect();
    let big = format!(
        "#pragma once
namespace llvm {{
class Big {{
public:
  int v;
  explicit Big(int x) : v(x) {{}}
{members}}};
int pick(const Big &);
inline Big operator+(Big a, Big b) {{ return Big(a.v + b.v); }}
inline Big operator-(Big a, Big b) {{ return Big(a.v - b.v); }}
inline bool operator==(Big a, Big b) {{ return a.v == b.v; }}
}}
"
    );
    let a = "#include \"big.h\"\nint llvm::pick(const Big &b) { return b.v * 2; }\n";
    let pick = "llvm::pick(const llvm::Big &)";
    for (tag, call, movers) in [("qualified", "llvm::pick", 4), ("found", "pick", 0)] {
        let main = format!(
            "#include \"big.h\"
int main() {{
  llvm::Big a(4), b(2);
  return {call}(a + b) == 12 && a - b == b && a.m8() == 12 ? 0 : 1;
}}
"
        );
        let files = [("big.h", &*big), ("a.cpp", a), ("m.cpp", &main)];
        for standard in STANDARDS {
            for on in [false, true] {
                let policy = format!("stay {pick}\n");
                let ran = run(tag, &files, &policy, on, standard);
                let end = ran.end();
                assert_eq!(end.movers, movers, "{tag}: {}", ran.out);
                assert!(ran.reached().is_empty(), "{}", ran.out);
                if movers == 4 {
                    assert_eq!((end.stop, end.plans), ("refusal_free", 1));
                    assert_eq!(end.stayers, [pick]);
                } else {
                    assert_eq!((end.stop, end.plans), ("base_verified", 2));
                    assert!(ran.out.contains("use of undeclared identifier 'pick'"));
                }
            }
        }
    }
}

/// KNOWN COST. A row says which class brings a function, not that a call needs
/// it. `twice` is only called by its qualified name: it moves on main, and the
/// rule keeps it.
#[test]
fn wp819_known_cost_a_function_that_no_call_finds_through_the_class_stays_too() {
    let num = NUM
        .replace("  Num abs() const { if (v < 0) return -(*this); return *this; }\n", "")
        .replace("inline Num operator-(Num);\n", "")
        .replace(
            "inline Num operator-(Num n) { n.flip(); return n; }",
            "inline int twice(const Num &n) { return n.get() * 2; }",
        );
    let main = "#include \"num.h\"
int a();
int main() {
  return a() == 62 && llvm::twice(llvm::Num(4)) == 8 && llvm::other(1) == 2 ? 0 : 1;
}
";
    let files = [("num.h", &*num), ("a.cpp", NUM_A), ("m.cpp", main)];
    let twice = "llvm::twice(const llvm::Num &)";
    for (on, stayers, movers) in
        [(false, vec!["llvm::Num", HASH], 2), (true, vec!["llvm::Num", HASH, twice], 1)]
    {
        let ran = run("qualified-only", &files, STAY_HASH, on, "c++20");
        let end = End { stop: "refusal_free", stayers, movers, plans: 1, judgments: 1 };
        assert_eq!(ran.end(), end, "{}", ran.out);
    }
}

/// The first plan holds the operator, and the judge then keeps `sz` for the
/// macro. The second plan still holds the operator: with it moved, the readers
/// lose `-(*this)` and nothing is published.
#[test]
fn wp819_what_is_held_before_the_first_plan_stays_in_the_next_plan() {
    let b = "#include \"num.h\"
#include \"dep/size.h\"
namespace llvm { int sz(int x) { return x + SIZE() - 4; } }
int b() { return llvm::Num(-llvm::Num(3)).get() + llvm::other(1) + llvm::sz(0); }
";
    let files =
        [("dep/size.h", SIZE), ("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", b), ("c.cpp", NUM_C)];
    for standard in STANDARDS {
        let on = run("both-holds", &files, STAY_HASH, true, standard);
        let stayers = vec!["llvm::Num", HASH, MINUS, "llvm::sz(int)"];
        let end = End { stop: "refusal_free", stayers, movers: 1, plans: 2, judgments: 2 };
        assert_eq!(on.end(), end, "{}", on.out);
        assert_eq!(on.reached(), [format!("1: {MINUS} < llvm::Num")]);
    }
}

/// `docs/wp/WP-819.md`, Interface: the census has the cause of a hold before
/// the first plan, and counts it.
#[test]
fn wp819_the_census_has_the_cause_of_a_hold_before_the_first_plan() {
    let files = [("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", NUM_B), ("c.cpp", NUM_C)];
    for standard in STANDARDS {
        let ran = run("plan-cause", &files, STAY_HASH, true, standard);
        assert_eq!(ran.reached(), [format!("1: {MINUS} < llvm::Num")]);
        assert_eq!(ran.cause(MINUS), Some("reach"));
        assert_eq!(ran.pinned_by_reach(), Some(1));
    }
}

/// The same for a hold of a judged stay: the destination has another `Num`, so
/// the first image is rejected.
#[test]
fn wp819_the_census_has_the_cause_of_a_hold_of_a_judged_stay() {
    let h = "#pragma once
namespace mason { struct Num { int w; }; }
namespace llvm {
struct Num { int v = 4; };
inline int twice(const Num &n) { return n.v * 2; }
inline int other(int x) { return x + 1; }
}
";
    let main = "#include \"h.h\"
int main() { llvm::Num n; return twice(n) == 8 && llvm::other(1) == 2 ? 0 : 1; }
";
    let twice = "llvm::twice(const llvm::Num &)";
    for standard in STANDARDS {
        let ran = run("stay-cause", &[("h.h", h), ("m.cpp", main)], "", true, standard);
        assert_eq!(ran.reached(), [format!("2: {twice} < llvm::Num")], "{}", ran.out);
        assert_eq!(ran.cause(twice), Some("reach"));
        assert_eq!(ran.pinned_by_reach(), Some(1));
    }
}

/// The entry of the first plan is the first of the run's stays, and no image
/// was rejected for it. The text names the first rejection all the same.
#[test]
fn wp819_the_text_names_the_first_rejection_after_the_entry_of_the_first_plan() {
    let h = "#pragma once
namespace llvm {
class Big { public: int v; };
inline int pick(const Big &b) { return b.v; }
}
";
    let main = "#include \"big.h\"
int main() { llvm::Big b{0}; return pick(b); }
";
    let policy = "stay llvm::pick(const llvm::Big &)\n";
    for standard in STANDARDS {
        let ran = run("text", &[("big.h", h), ("m.cpp", main)], policy, true, standard);
        assert!(ran.out.contains("judged control: nothing to publish"), "{}", ran.out);
        assert!(ran.out.contains("\nfirst rejected "), "{}", ran.out);
    }
}

/// The switch is for the judged engine. Without it a run ends as it does
/// without the variable.
#[test]
fn wp819_without_the_judged_engine_the_switch_does_nothing() {
    let files = [("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", NUM_B), ("c.cpp", NUM_C)];
    for standard in STANDARDS {
        let [on, off] = [Some("1"), None]
            .map(|switch| run_with("plain", &files, STAY_HASH, switch, false, standard));
        let end = |ran: &Ran| {
            let census = get_field(&ran.summary, "stayer_census").unwrap();
            let stop = get_str(&ran.summary, "stop_reason").unwrap().to_owned();
            (stop, get_u64(census, "movers"), get_u64(census, "stayers"), ran.patch())
        };
        assert_eq!(end(&on), end(&off), "{}", on.out);
        assert_eq!(end(&on).0, "refusal_free", "{}", on.out);
        assert!(!on.out.contains("found only through"), "{}", on.out);
    }
}

/// Only `1` turns the trial on.
#[test]
fn wp819_another_value_of_the_variable_is_off() {
    let files = [("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", NUM_B), ("c.cpp", NUM_C)];
    for standard in STANDARDS {
        for value in ["false", "0", ""] {
            let ran = run_with("value", &files, STAY_HASH, Some(value), true, standard);
            let stayers = vec!["llvm::Num", HASH, MINUS, OTHER];
            let end = End { stop: "base_verified", stayers, movers: 0, plans: 2, judgments: 2 };
            assert_eq!(ran.end(), end, "{value:?}: {}", ran.out);
            assert!(!ran.out.contains("found only through"), "{}", ran.out);
        }
    }
}

/// `spec/landed/migrate/WP-863.md` §5: the spread of one stay. A policy keeps the
/// friend of a class. The class stays with it, then its operator, which is found
/// only through the class, and no more: `other` moves in the first plan. The use
/// is an operator expression in a second file and in a member.
#[test]
fn wp863_a_friend_that_stays_keeps_its_class_and_no_more() {
    let b = NUM_B.replace("llvm::Num(-llvm::Num(3)).get()", "(-llvm::Num(3)).get()");
    assert_ne!(b, NUM_B);
    let files = [("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", &*b), ("c.cpp", NUM_C)];
    for standard in STANDARDS {
        let ran = run("friend", &files, STAY_HASH, true, standard);
        let stayers = vec!["llvm::Num", HASH, MINUS];
        let end = End { stop: "refusal_free", stayers, movers: 1, plans: 1, judgments: 1 };
        assert_eq!(ran.end(), end, "{}", ran.out);
        let line = "+int b() { return (-llvm::Num(3)).get() + mason::other(1); }";
        assert!(ran.patch().contains(line), "{}", ran.patch());
    }
}
