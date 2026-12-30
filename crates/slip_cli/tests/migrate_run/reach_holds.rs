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
/// The namespace that moves here, and where it goes.
const LLVM: [&str; 2] = ["llvm", "mason"];

pub(super) struct Ran {
    pub(super) root: case_scratch::Scratch,
    pub(super) summary: Value,
    pub(super) out: String,
}

/// What a run ends with.
#[derive(Debug, PartialEq)]
pub(super) struct End<'a> {
    pub(super) stop: &'a str,
    pub(super) stayers: Vec<&'a str>,
    pub(super) movers: u64,
    pub(super) plans: usize,
    pub(super) judgments: u64,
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

    pub(super) fn end(&self) -> End<'_> {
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
        get_u64(get_field(census, "pinned_by_class").unwrap(), "hold:reach")
    }

    pub(super) fn patch(&self) -> String {
        fs::read_to_string(self.root.join("final.patch")).unwrap_or_default()
    }
}

fn units<'a>(files: &[(&'a str, &str)]) -> Vec<&'a str> {
    let names = files.iter().map(|f| f.0);
    names.filter(|name| Path::new(name).extension().is_some_and(|e| e == "cpp")).collect()
}

/// One run of the engine from `llvm` to `mason`, with the switch off or on. The
/// files below `dep/` are read-only.
pub(super) fn run(
    tag: &str,
    files: &[(&str, &str)],
    policy: &str,
    on: bool,
    standard: &str,
) -> Ran {
    run_with(LLVM, tag, files, policy, on.then_some("1"), &JUDGED, standard)
}

/// The same between two other namespaces, `names`, with the switch off.
pub(super) fn run_between(
    names: [&str; 2],
    tag: &str,
    files: &[(&str, &str)],
    policy: &str,
    standard: &str,
) -> Ran {
    run_with(names, tag, files, policy, None, &JUDGED, standard)
}

/// The options of the judged engine.
pub(super) const JUDGED: [&str; 3] = ["--judged-control", "--judge-rounds", "40"];

/// A run with the variable at `switch`, with the options `mode`.
pub(super) fn run_with(
    names: [&str; 2],
    tag: &str,
    files: &[(&str, &str)],
    policy: &str,
    switch: Option<&str>,
    mode: &[&str],
    standard: &str,
) -> Ran {
    let compiler = oracle::oracle().as_command_word();
    run_as(compiler, names, tag, files, policy, switch, mode, standard)
}

/// The same with `compiler` as the first word of each command.
#[allow(clippy::too_many_arguments, reason = "the inputs of `run_with` and the compiler")]
pub(super) fn run_as(
    compiler: &Path,
    [from, to]: [&str; 2],
    tag: &str,
    files: &[(&str, &str)],
    policy: &str,
    switch: Option<&str>,
    mode: &[&str],
    standard: &str,
) -> Ran {
    let value = switch.unwrap_or("unset");
    let root = test_root(&format!("reach-holds-{tag}-{standard}-{value}{}", mode.concat()));
    let src = root.join("src");
    fs::create_dir_all(src.join("dep")).unwrap();
    for (path, text) in files {
        fs::write(src.join(path), text).unwrap();
    }
    let units = units(files);
    let cdb = write_cdb_standard(&src, compiler, &units, standard);
    fs::write(root.join("policy"), policy).unwrap();
    let mut command = proc::program(slip_bin());
    command.args(["migrate", "run", "--from", from, "--to", to, "-j", "1"]);
    command.arg("--closed-world").args(mode);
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
    back_out::add_to(&mut command);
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
    let _back_out = back_out::back_out();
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
    let _back_out = back_out::back_out();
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
            // WP-820 §2: what the trial adds to a step is one of its keys.
            let [hold] = rows(control(&on.summary), "holds") else { panic!("{}", on.out) };
            let keys = rows(hold, "keys").iter();
            let mut keys: Vec<_> = keys.map(|k| (name(k), get_str(k, "why").unwrap())).collect();
            keys.sort_unstable();
            assert_eq!(keys, [(HASH, "finding"), (MINUS, "reach")], "{tag}");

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
    let _back_out = back_out::back_out();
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
    let _back_out = back_out::back_out();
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
    let _back_out = back_out::back_out();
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

        // The comparison refuses the image below and names the function, which
        // stays in a second plan (WP-799).
        let off = run("print", &files, "stay llvm::Holder\n", false, standard);
        let stayers = vec!["llvm::Holder", print];
        let end = End { stop: "refusal_free", stayers, movers: 2, plans: 2, judgments: 2 };
        assert_eq!(off.end(), end, "{}", off.out);
        assert!(off.out.contains("not confirmed"), "{}", off.out);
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
    let _back_out = back_out::back_out();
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
    let _back_out = back_out::back_out();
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
        assert_eq!(ran.cause(MINUS), Some("hold:reach"));
        assert_eq!(ran.pinned_by_reach(), Some(1));
    }
}

/// The same for a hold of a judged stay: the destination has another `Num`, so
/// the first image is rejected.
#[test]
fn wp819_the_census_has_the_cause_of_a_hold_of_a_judged_stay() {
    let _back_out = back_out::back_out();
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
        assert_eq!(ran.cause(twice), Some("hold:reach"));
        assert_eq!(ran.pinned_by_reach(), Some(1));
    }
}

/// The entry of the first plan is the first of the run's stays, and no image
/// was rejected for it. The text names the first rejection all the same.
#[test]
fn wp819_the_text_names_the_first_rejection_after_the_entry_of_the_first_plan() {
    let _back_out = back_out::back_out();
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
        // WP-820 §2: a hold answers a rejection, and the first plan has none.
        let control = control(&ran.summary);
        assert_eq!(rows(control, "stays").len(), rows(control, "holds").len() + 1, "{}", ran.out);
    }
}

/// The switch is for the judged engine. Without it a run ends as it does
/// without the variable.
#[test]
fn wp819_without_the_judged_engine_the_switch_does_nothing() {
    let files = [("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", NUM_B), ("c.cpp", NUM_C)];
    for standard in STANDARDS {
        let [on, off] = [Some("1"), None].map(|switch| {
            run_with(LLVM, "plain", &files, STAY_HASH, switch, &["--site-ladders"], standard)
        });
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
    let _back_out = back_out::back_out();
    let files = [("num.h", NUM), ("a.cpp", NUM_A), ("b.cpp", NUM_B), ("c.cpp", NUM_C)];
    for standard in STANDARDS {
        for value in ["false", "0", ""] {
            let ran = run_with(LLVM, "value", &files, STAY_HASH, Some(value), &JUDGED, standard);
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

// WP-857: the uses of a function, beside what its declaration says.

const SINCE_17: [&str; 3] = ["c++17", "c++20", "c++23"];
/// The class stays by its friend, as `Num` does. `!=` is written with `==`.
const LOC: &str = "#pragma once
#include \"dep/p.h\"
namespace llvm {
class Loc {
  int v;
public:
  explicit Loc(int x) : v(x) {}
  int raw() const { return v; }
  friend int hash_value(const Loc &);
};
int hash_value(const Loc &);
inline bool operator==(const Loc &a, const Loc &b) { return a.raw() == b.raw(); }
inline bool operator!=(const Loc &a, const Loc &b) { return !(a == b); }
inline bool operator<(const Loc &a, const Loc &b) { return a.raw() < b.raw(); }
inline bool operator>(const Loc &a, const Loc &b) { return a.raw() > b.raw(); }
inline bool operator<=(const Loc &a, const Loc &b) { return a.raw() <= b.raw(); }
inline bool operator>=(const Loc &a, const Loc &b) { return a.raw() >= b.raw(); }
inline int other(int x) { return x + 1; }
";
const DEP: &str = "#pragma once
namespace mason { template <class T> struct Info; }
namespace dep {
struct P { int n; };
template <class T> int shown(const T &) { return 9; }
}
";
const LOC_A: &str = "#include \"loc.h\"
int llvm::hash_value(const Loc &l) { return l.v * 31; }
int a() { return hash_value(llvm::Loc(2)); }
";
const STAY_LOC: &str = "stay llvm::hash_value(const llvm::Loc &)\n";
const EQUAL: &str = "llvm::operator==(const llvm::Loc &, const llvm::Loc &)";
/// The destination compares two of them, in the header of the class.
const IS_EQUAL: &str = "namespace mason {
template <> struct Info<llvm::Loc> {
  static bool isEqual(llvm::Loc a, llvm::Loc b) { return a == b; }
};
}
";

/// The six operators of `Loc`, by name.
fn comparisons() -> Vec<String> {
    let ops = ["!=", "<", "<=", "==", ">", ">="];
    ops.map(|op| format!("llvm::operator{op}(const llvm::Loc &, const llvm::Loc &)")).into()
}

/// A run on `Loc` with `inside` at the end of its namespace and `outside`
/// after it. The program returns 0 if `test` holds.
fn run_loc(
    tag: &str,
    [inside, outside, test]: [&str; 3],
    policy: &str,
    on: bool,
    standard: &str,
) -> Ran {
    let header = format!("{LOC}{inside}}}\n{outside}");
    let main = format!(
        "#include \"loc.h\"
int a();
int main() {{
  llvm::Loc x(1), y(2);
  bool all = x != y && x < y && y > x && x <= y && y >= x && llvm::other(1) == 2;
  return all && a() == 62 && {test} ? 0 : 1;
}}
"
    );
    let files = [("dep/p.h", DEP), ("loc.h", &*header), ("a.cpp", LOC_A), ("m.cpp", &main)];
    run(tag, &files, policy, on, standard)
}

/// With the switch the run publishes after one judgment. `Loc`, its friend,
/// its operators and `held` stay, each of `held` for the unit after it,
/// `kept` stays for a tie, and `movers` units move. Without it none moves, after
/// two plans, or after three if an error is put on a refused invocation first.
fn holds_with_loc(
    tag: &str,
    program: [&str; 3],
    held: &[(&str, &str)],
    kept: &[&str],
    movers: u64,
) -> [Ran; 3] {
    SINCE_17.map(|standard| {
        let on = run_loc(tag, program, STAY_LOC, true, standard);
        let operators = comparisons();
        let mut stayers = vec!["llvm::Loc", "llvm::hash_value(const llvm::Loc &)"];
        stayers.extend(operators.iter().map(String::as_str));
        stayers.extend(held.iter().map(|(name, _)| name).chain(kept));
        stayers.sort_unstable();
        let end = End { stop: "refusal_free", stayers, movers, plans: 1, judgments: 1 };
        assert_eq!(on.end(), end, "{tag}: {}", on.out);
        let by_class = operators.iter().map(|name| (&**name, "llvm::Loc"));
        let mut reached: Vec<_> = by_class
            .chain(held.iter().copied())
            .map(|(name, from)| format!("1: {name} < {from}"))
            .collect();
        reached.sort_unstable();
        assert_eq!(on.reached(), reached, "{tag}");

        let off = run_loc(tag, program, STAY_LOC, false, standard);
        let end = off.end();
        // In these two an operator is called by its name in an invocation. The error
        // there is put on it, and the operator stays. The errors at the comparisons
        // have no place and return, so all that the reader has stays one plan later
        // than before WP-898.
        let plans = if matches!(tag, "name-macro" | "name-class") { 3 } else { 2 };
        assert_eq!((end.stop, end.movers, end.plans), ("base_verified", 0, plans), "{tag}");
        assert!(off.reached().is_empty(), "{}", off.out);
        on
    })
}

/// The reproduction. The header of the class compares two of them where only
/// the class finds `==`. In the facts of one file that use replaces the
/// potential reach of `==` (`LookupHoldsFact::from_rows`, `spec/migrate.md`
/// §2.2, kind 7), and the rule read only the latter: it held the five others,
/// and the body of `!=` lost `==`.
#[test]
fn wp857_an_operator_that_the_header_of_its_class_uses_stays_with_the_others() {
    let _back_out = back_out::back_out();
    let full = "struct Full : Loc {
  int file = 0;
  explicit Full(int x) : Loc(x) {}
  friend bool operator==(const Full &a, const Full &b) {
    return a.raw() == b.raw() && a.file == b.file;
  }
};
inline bool same(Full a, Loc b) { return a <= b && static_cast<Loc>(a) == b; }
";
    let test = "mason::Info<llvm::Loc>::isEqual(x, x) && same(llvm::Full(1), x) \
                && llvm::Full(1) == llvm::Full(1)";
    for on in holds_with_loc("equal", [full, IS_EQUAL, test], &[], &[], 4) {
        assert!(on.patch().contains("+namespace mason"), "{}", on.patch());
    }
    let off = run_loc("equal", [full, IS_EQUAL, test], STAY_LOC, false, "c++17");
    assert!(off.out.contains("invalid operands to binary expression"), "{}", off.out);
}

/// The same loss for each other use that cannot be qualified: an operator from
/// a third namespace, the two calls of a range-`for`, a macro of the header,
/// and a function that a using-declaration brings to the class.
#[test]
fn wp857_a_use_beside_the_class_that_cannot_be_qualified_holds_its_function() {
    let _back_out = back_out::back_out();
    let equal = "namespace user { inline bool eq(llvm::Loc a, llvm::Loc b) { return a == b; } }\n";
    holds_with_loc("third", ["", equal, "user::eq(x, x)"], &[], &[], 1);

    let range = "inline const int *begin(const Loc &) { static int n[2] = {3, 4}; return n; }
inline const int *end(const Loc &l) { return begin(l) + 2; }
";
    let sum = "namespace user {
inline int sum(const llvm::Loc &l) { int s = 0; for (int i : l) s += i; return s; }
}
";
    let held = [
        ("llvm::begin(const llvm::Loc &)", "llvm::Loc"),
        ("llvm::end(const llvm::Loc &)", "llvm::Loc"),
    ];
    holds_with_loc("range", [range, sum, "user::sum(x) == 7"], &held, &[], 1);

    let twice = "inline int twice(const Loc &l) { return l.raw() * 2; }\n";
    let call = "#define TWICE(l) twice(l)
namespace user { inline int f(llvm::Loc l) { return TWICE(l); } }
";
    let held = [("llvm::twice(const llvm::Loc &)", "llvm::Loc")];
    holds_with_loc("macro", [twice, call, "user::f(x) == 2"], &held, &[], 1);

    let call = "namespace user { inline int f(llvm::Loc l) { return shown(l); } }\n";
    let held = [("llvm::shown", "llvm::Loc")];
    holds_with_loc("using", ["using dep::shown;\n", call, "user::f(x) == 9"], &held, &[], 1);
}

/// A call by name that only the class finds is not respelled, so its function
/// stays. It makes no difference which file has the call.
#[test]
fn wp857_a_call_by_name_that_only_the_class_finds_holds_its_function() {
    let _back_out = back_out::back_out();
    let twice = "inline int twice(const Loc &l) { return l.raw() * 2; }\n";
    let call = "namespace user { inline int f(llvm::Loc l) { return twice(l); } }\n";
    let held = [("llvm::twice(const llvm::Loc &)", "llvm::Loc")];
    holds_with_loc("name-one", [twice, call, "user::f(x) == 2"], &held, &[], 1);
    holds_with_loc("name-two", [twice, "", "twice(x) == 2"], &held, &[], 1);
}

/// `Keep` stays for the friend. Its calls by name are found by ordinary lookup
/// too. They hold nothing: both functions move, and the calls are respelled.
#[test]
fn wp857_a_call_by_name_that_ordinary_lookup_finds_holds_nothing() {
    let _back_out = back_out::back_out();
    let inside = "struct Free { int n = 3; };
inline int pick(int x) { return x * 5; }
inline int both(const Loc &a, const Free &b) { return a.raw() + b.n; }
class Keep {
public:
  int go(const Loc &l) { return pick(l.raw()) + both(l, Free{}); }
  friend int hash_value(const Loc &);
};
";
    let program = [inside, "", "llvm::Keep().go(x) == 9"];
    for on in holds_with_loc("ordinary-name", program, &[], &["llvm::Keep"], 4) {
        assert!(on.patch().contains("mason::pick(l.raw())"), "{}", on.patch());
    }
}

/// No class brings these operators: a member of `Keep`, which stays, finds
/// them by ordinary lookup alone, and cannot name them.
#[test]
fn wp857_an_operator_that_only_the_inside_of_what_stays_finds_stays() {
    let _back_out = back_out::back_out();
    let inside = "inline int operator+(const dep::P &p, int x) { return p.n + x; }
inline int operator\"\"_five(unsigned long long x) { return int(x) * 5; }
class Keep {
public:
  int go() { return (dep::P{1} + 1) + 2_five; }
  friend int hash_value(const Loc &);
};
";
    let held = [
        ("llvm::operator+(const dep::P &, int)", "llvm::Keep"),
        ("llvm::operator\"\"_five(unsigned long long)", "llvm::Keep"),
    ];
    let program = [inside, "", "llvm::Keep().go() == 12"];
    holds_with_loc("ordinary", program, &held, &["llvm::Keep"], 1);
}

/// One of the two classes that bring the operator moves, and so does the
/// operator: the use still finds it there.
#[test]
fn wp857_an_operator_that_a_moving_class_brings_too_moves() {
    let _back_out = back_out::back_out();
    let inside = "struct Free { int n = 3; };
inline int operator+(const Loc &a, const Free &b) { return a.raw() + b.n; }
";
    let use_it = "namespace user { inline int f(llvm::Loc l) { return l + llvm::Free{}; } }\n";
    holds_with_loc("second", [inside, use_it, "user::f(x) == 4"], &[], &[], 3);
}

/// The program of the reproduction, where nothing stays: nothing is held.
#[test]
fn wp857_the_uses_hold_nothing_when_no_class_stays() {
    for standard in SINCE_17 {
        for on in [false, true] {
            let program = ["", IS_EQUAL, "mason::Info<llvm::Loc>::isEqual(x, x)"];
            let ran = run_loc("all-move", program, "", on, standard);
            let end =
                End { stop: "refusal_free", stayers: vec![], movers: 9, plans: 1, judgments: 1 };
            assert_eq!(ran.end(), end, "{}", ran.out);
        }
    }
}

/// Without `!=`, `a != b` is the rewritten `!(a == b)` since C++20.
#[test]
fn wp857_a_rewritten_comparison_holds_the_operator_that_it_calls() {
    let header = LOC
        .replace("inline bool operator!=(const Loc &a, const Loc &b) { return !(a == b); }\n", "")
        + "}
namespace user { inline bool ne(llvm::Loc a, llvm::Loc b) { return a != b; } }
";
    let main = "#include \"loc.h\"
int a();
int main() {
  return a() == 62 && user::ne(llvm::Loc(1), llvm::Loc(2)) && llvm::other(1) == 2 ? 0 : 1;
}
";
    let files = [("dep/p.h", DEP), ("loc.h", &*header), ("a.cpp", LOC_A), ("m.cpp", main)];
    for standard in STANDARDS {
        let on = run("rewritten", &files, STAY_LOC, true, standard);
        let end = on.end();
        assert_eq!((end.stop, end.movers, end.plans), ("refusal_free", 1, 1), "{}", on.out);
        assert!(on.reached().contains(&format!("1: {EQUAL} < llvm::Loc")), "{}", on.out);
    }
}

/// A `static_assert` has no key, so the fold keeps it. The operator that it
/// finds by ordinary lookup stays with it, and the rest moves.
#[test]
fn wp857_an_operator_that_an_assertion_finds_stays_with_it() {
    let _back_out = back_out::back_out();
    let header = "#pragma once
#include \"dep/p.h\"
namespace llvm {
constexpr int operator+(const dep::P &p, int x) { return p.n + x; }
}
namespace llvm { static_assert(dep::P{1} + 1 == 2, \"\"); }
namespace llvm {
inline int other(int x) { return x + 1; }
}
";
    let main = "#include \"h.h\"\nint main() { return llvm::other(1) == 2 ? 0 : 1; }\n";
    let files = [("dep/p.h", DEP), ("h.h", header), ("m.cpp", main)];
    let plus = "llvm::operator+(const dep::P &, int)";
    for standard in SINCE_17 {
        let on = run("assert", &files, "", true, standard);
        let stayers = vec![plus];
        let end = End { stop: "refusal_free", stayers, movers: 1, plans: 1, judgments: 1 };
        assert_eq!(on.end(), end, "{}", on.out);
        assert_eq!(on.reached(), [format!("1: {plus} < (a unit without a key)")]);

        let off = run("assert", &files, "", false, standard);
        let stayers = vec![plus, OTHER];
        let end = End { stop: "base_verified", stayers, movers: 0, plans: 2, judgments: 2 };
        assert_eq!(off.end(), end, "{}", off.out);
    }
}

/// `five` is called in the body of a macro, by a member of a class that stays.
/// Ordinary lookup alone finds it, so the row has that route and holds nothing:
/// the plan can qualify the call.
#[test]
fn wp857_a_call_in_a_macro_body_holds_nothing() {
    let _back_out = back_out::back_out();
    let inside = "inline int five(int l) { return l * 5; }
#define FIVE(l) five(l)
class Keep {
public:
  int go() { return FIVE(1); }
  friend int hash_value(const Loc &);
};
";
    let p = [inside, "", "llvm::Keep().go() == 5"];
    for on in holds_with_loc("m", p, &[], &["llvm::Keep"], 2) {
        assert!(on.patch().contains("mason::five"));
    }
}

/// The same for a call that finds its function through a using-declaration:
/// the declaration moves.
#[test]
fn wp857_a_call_through_a_using_declaration_holds_nothing() {
    let _back_out = back_out::back_out();
    let inside = "using dep::shown;
class Keep {
public:
  int go() { return shown(1); }
  friend int hash_value(const Loc &);
};
";
    let p = [inside, "", "llvm::Keep().go() == 9"];
    for on in holds_with_loc("u", p, &[], &["llvm::Keep"], 2) {
        assert!(on.patch().contains("mason::shown"), "{}", on.patch());
    }
}

const PLUS: &str = "inline int operator+(const dep::P &p, int x) { return p.n + x; }\n";
/// A using-declaration of another namespace's operator.
const OPS: &str = "}
namespace ops { inline int operator-(const dep::P &p, int x) { return p.n - x; } }
namespace llvm {
using ops::operator-;
";
const PLUS_NAME: &str = "llvm::operator+(const dep::P &, int)";

/// `Keep`, which stays, with `body` as the body of its member, after `before`.
fn keep(before: &str, body: &str) -> String {
    format!(
        "{before}class Keep {{
public:
  int go() {{ {body} }}
  friend int hash_value(const Loc &);
}};
"
    )
}

/// An operator in the body of a macro is a use in operator notation too
/// (`h_op`), and holds its function. Written in the same function without the
/// macro as well, both uses have one row.
#[test]
fn wp857_an_operator_in_a_macro_body_holds_its_function() {
    let _back_out = back_out::back_out();
    let plus = format!("{PLUS}#define ADD(p) ((p) + 1)\n");
    for (tag, body, value) in [
        ("op-macro", "return ADD(dep::P{1});", 2),
        ("op-both", "dep::P p{1}; return ADD(p) + (p + 2);", 5),
    ] {
        let inside = keep(&plus, body);
        let test = format!("llvm::Keep().go() == {value}");
        holds_with_loc(tag, [&inside, "", &test], &[(PLUS_NAME, "llvm::Keep")], &["llvm::Keep"], 1);
    }
}

/// One function is used in operator notation and by its name, with the same
/// routes and holder: in a macro body, through a using-declaration, and where
/// only the class finds it. One row is left of the two, and it is the
/// operator's (`LookupHoldsFact::from_rows`).
#[test]
fn wp857_a_call_by_name_does_not_hide_the_operator_notation_beside_it() {
    let _back_out = back_out::back_out();
    let plus = format!("{PLUS}#define ADD(p) operator+(p, 1)\n");
    let inside = keep(&plus, "dep::P p{1}; return ADD(p) + (p + 2);");
    let held = [(PLUS_NAME, "llvm::Keep")];
    let kept = ["llvm::Keep"];
    holds_with_loc("name-macro", [&inside, "", "llvm::Keep().go() == 5"], &held, &kept, 1);

    let inside = keep(OPS, "dep::P p{9}; return operator-(p, 1) + (p - 2);");
    let held = [("llvm::operator-", "llvm::Keep")];
    holds_with_loc("name-using", [&inside, "", "llvm::Keep().go() == 15"], &held, &kept, 1);

    let inside = "inline bool same(const Loc &a, const Loc &b) { return a == b; }\n";
    let outside = "#define EQ(a, b) operator==(a, b)
namespace user {
inline bool eq(llvm::Loc a, llvm::Loc b) { return a == b && EQ(b, a); }
}
";
    let test = "llvm::same(x, x) && user::eq(x, x)";
    let held = [("llvm::same(const llvm::Loc &, const llvm::Loc &)", "llvm::Loc")];
    holds_with_loc("name-class", [inside, outside, test], &held, &[], 1);
}

/// A range-`for` applies `!=`, `++` and `*` without writing them, and no plan
/// can qualify them. Ordinary lookup from inside `Keep` finds them (`h_imp`).
#[test]
fn wp857_the_operators_of_a_range_for_stay_with_the_class_that_has_it() {
    let _back_out = back_out::back_out();
    let it = "}
namespace dep {
struct It { int n; };
struct Upto { int n; It begin() const { return {0}; } It end() const { return {n}; } };
}
namespace llvm {
inline bool operator!=(const dep::It &a, const dep::It &b) { return a.n != b.n; }
inline dep::It &operator++(dep::It &i) { ++i.n; return i; }
inline int operator*(const dep::It &i) { return i.n; }
";
    let inside = keep(it, "int s = 0; for (int i : dep::Upto{4}) s += i; return s;");
    let held = [
        ("llvm::operator!=(const dep::It &, const dep::It &)", "llvm::Keep"),
        ("llvm::operator++(dep::It &)", "llvm::Keep"),
        ("llvm::operator*(const dep::It &)", "llvm::Keep"),
    ];
    let program = [&*inside, "", "llvm::Keep().go() == 6"];
    holds_with_loc("range-ops", program, &held, &["llvm::Keep"], 1);
}

/// Text that cannot be written, in the namespace: a class of a read-only file
/// uses `+` in operator notation, or calls `five` by name.
fn run_read_only(tag: &str, body: &str, value: i32, on: bool, standard: &str) -> Ran {
    let header = format!(
        "#pragma once
#include \"dep/p.h\"
namespace llvm {{
{PLUS}inline int five(int x) {{ return x * 5; }}
inline int other(int x) {{ return x + 1; }}
}}
"
    );
    let fixed =
        format!("#pragma once\nnamespace llvm {{ struct Fixed {{ int go() {{ {body} }} }}; }}\n");
    let main = format!(
        "#include \"h.h\"
#include \"dep/fixed.h\"
int main() {{ return llvm::Fixed().go() == {value} && llvm::other(1) == 2 ? 0 : 1; }}
"
    );
    let files = [("dep/p.h", DEP), ("h.h", &*header), ("dep/fixed.h", &*fixed), ("m.cpp", &main)];
    run(tag, &files, "", on, standard)
}

/// An operator in a read-only file has the class `h_op` too, and holds its
/// function.
#[test]
fn wp857_an_operator_in_a_read_only_file_holds_its_function() {
    let _back_out = back_out::back_out();
    for standard in SINCE_17 {
        let on = run_read_only("ro-op", "return dep::P{1} + 1;", 2, true, standard);
        let stayers = vec![PLUS_NAME];
        let end = End { stop: "refusal_free", stayers, movers: 2, plans: 1, judgments: 1 };
        assert_eq!(on.end(), end, "{}", on.out);
        assert_eq!(on.reached(), [format!("1: {PLUS_NAME} < llvm::Fixed")]);

        let off = run_read_only("ro-op", "return dep::P{1} + 1;", 2, false, standard);
        let end = off.end();
        assert_eq!((end.stop, end.movers, end.plans), ("base_verified", 0, 2), "{}", off.out);
    }
}

/// LIMIT. In this program a member function of a class in a read-only file
/// calls `five(1)` (`h_ro`), and the call holds nothing. Other calls by name in
/// a read-only file can hold. The judge decides about the image with the
/// function moved: it refuses it, and nothing is published, as with the switch
/// off.
#[test]
fn wp857_limit_a_call_by_name_in_a_read_only_file_holds_nothing() {
    let _back_out = back_out::back_out();
    for standard in SINCE_17 {
        for on in [true, false] {
            let ran = run_read_only("ro-name", "return five(1);", 5, on, standard);
            let stayers = vec!["llvm::five(int)", PLUS_NAME, OTHER];
            let end = End { stop: "base_verified", stayers, movers: 0, plans: 2, judgments: 2 };
            assert_eq!(ran.end(), end, "{}", ran.out);
            assert!(ran.reached().is_empty(), "{}", ran.out);
        }
    }
}

/// With `Keep` staying, `function` is not held although no spelling of the plan
/// makes the image right: the judge refuses it. If the place names `function`,
/// it stays then and the rest is published (WP-884). If not, all stays.
fn is_not_held(tag: &str, program: [&str; 3], function: &str, named: bool) {
    let (stop, movers) = if named { ("refusal_free", 1) } else { ("base_verified", 0) };
    for standard in SINCE_17 {
        let ran = run_loc(tag, program, STAY_LOC, true, standard);
        let end = ran.end();
        assert_eq!((end.stop, end.movers, end.plans), (stop, movers, 2), "{}", ran.out);
        assert!(end.stayers.contains(&function), "{}", ran.out);
        let said = format!("stays {function}: refuted_name\n");
        assert_eq!(ran.out.contains(&said), named, "{}", ran.out);
        assert_eq!(ran.reached().len(), comparisons().len(), "{:?}", ran.reached());
        assert!(ran.reached().iter().all(|unit| !unit.contains(function)), "{}", ran.out);
    }
}

/// LIMIT. In these three programs (in the text, in a macro body, through a
/// using-declaration) an operator called by its name is not held, and unlike a
/// call of `five` the plan does not respell it. Another call of an operator by
/// its name can hold it.
#[test]
fn wp857_limit_an_operator_called_by_its_name_is_not_held() {
    let _back_out = back_out::back_out();
    let test = "llvm::Keep().go() == 2";
    let inside = keep(PLUS, "return operator+(dep::P{1}, 1);");
    is_not_held("name-plain", [&inside, "", test], PLUS_NAME, true);
    let plus = format!("{PLUS}#define ADD(p) operator+(p, 1)\n");
    let inside = keep(&plus, "return ADD(dep::P{1});");
    // Its error is at the invocation, whose place was refused (WP-898).
    is_not_held("name-macro-alone", [&inside, "", test], PLUS_NAME, true);
    let inside = keep(OPS, "return operator-(dep::P{3}, 1);");
    is_not_held("name-using-alone", [&inside, "", test], "llvm::operator-", false);
}

/// LIMIT. In a template that nothing instantiates, `t + 1` has only the row of
/// a candidate (`h_dep`, `spec/migrate.md` §2.2, kind 35), which does not say
/// whether an operator or a name found it. The operator is not held, and moves:
/// the code is equal, also in the reader that holds no moved name (WP-907). An
/// instance that picks the operator has a use of its own.
#[test]
fn wp857_limit_an_operator_in_a_template_holds_only_from_an_instance() {
    let _back_out = back_out::back_out();
    let inside = format!(
        "{PLUS}class Keep {{
public:
  template <class T> int add(T t) {{ return t + 1; }}
  friend int hash_value(const Loc &);
}};
"
    );
    let program = [&*inside, "", "sizeof(llvm::Keep) == 1"];
    holds_with_loc("no-instance", program, &[], &["llvm::Keep"], 2);
    let held = [(PLUS_NAME, "llvm::Keep")];
    let program = [&*inside, "", "llvm::Keep().add(dep::P{1}) == 2"];
    holds_with_loc("instance", program, &held, &["llvm::Keep"], 1);
}

/// LIMIT, the other way round. A `static_assert` has no key, so the row of a
/// use in it leaves out what ordinary lookup finds if a class finds it too
/// (`spec/migrate.md` §2.2, kind 7, "Units"). It reads as a call that only the
/// class finds, and holds `any`, whose call in a macro body could be left alone.
#[test]
fn wp857_limit_a_call_in_a_macro_body_of_an_assertion_holds_its_function() {
    let inside = "}
namespace dep { struct Any { template <class T> Any(const T &) {} }; }
namespace llvm {
inline int any(dep::Any) { return 3; }
#define ANY(x) any(x)
}
namespace llvm { static_assert(sizeof(ANY(Loc(1))) == sizeof(int), \"\"); }
namespace llvm {
";
    let program = [inside, "", "llvm::any(1) == 3"];
    for standard in SINCE_17 {
        let on = run_loc("assert-name", program, STAY_LOC, true, standard);
        let end = on.end();
        assert_eq!((end.stop, end.movers, end.plans), ("refusal_free", 1, 1), "{}", on.out);
        assert!(on.reached().contains(&"1: llvm::any(dep::Any) < llvm::Loc".to_owned()));
        assert_eq!(on.reached().len(), comparisons().len() + 1, "{:?}", on.reached());
    }
}

/// LIMIT, the same over-holding for a holder that has a key. Ordinary lookup
/// finds `gen` through `using namespace detail;`, and so does the class `Tag`,
/// which stays. The row then leaves the ordinary route out (`spec/migrate.md`
/// §2.2, kind 7, "Units"), reads as a call that only the class finds, and holds
/// `gen`. The cost: two units move, where without the rule three do. Nothing did
/// while the image kept an empty `mason::detail` (WP-932), which the directive
/// then named. A row that kept its ordinary route beside the route through the class
/// would cure it.
#[test]
fn wp857_limit_a_macro_call_found_through_a_using_directive_holds_its_function() {
    let _back_out = back_out::back_out();
    let header = "#pragma once
namespace llvm {
namespace detail {
class Tag { public: friend int th(const Tag &); };
int th(const Tag &);
template <class T> int gen(const T &) { return 5; }
}
using namespace detail;
#define GEN(x) gen(x)
class Keep { public: int go() { return GEN(detail::Tag()); } };
inline int other(int x) { return x + 1; }
}
";
    let main = "#include \"u.h\"
int llvm::detail::th(const Tag &) { return 1; }
int main() { return llvm::other(1) == 2 && llvm::Keep().go() == 5 ? 0 : 1; }
";
    let files = [("u.h", header), ("m.cpp", main)];
    let policy = "stay llvm::detail::th(const llvm::detail::Tag &)\n";
    for standard in SINCE_17 {
        let on = run("directive", &files, policy, true, standard);
        let end = on.end();
        assert_eq!((end.stop, end.movers), ("refusal_free", 2), "{}", on.out);
        assert_eq!(on.reached(), ["1: llvm::detail::gen < llvm::detail::Tag"], "{}", on.out);
        assert!(on.patch().contains("+#define GEN(x) ::llvm::detail::gen(x)"), "{}", on.patch());

        let off = run("directive", &files, policy, false, standard);
        let stayers = vec!["llvm::detail::Tag", "llvm::detail::th(const llvm::detail::Tag &)"];
        let end = End { stop: "refusal_free", stayers, movers: 3, plans: 1, judgments: 1 };
        assert_eq!(off.end(), end, "{}", off.out);
        assert!(off.reached().is_empty(), "{}", off.out);
    }
}

/// LIMIT, the same row in a read-only file. The `static_assert` has no key, so
/// its row leaves out that ordinary lookup finds `any` too, and holds it. The
/// same call in a member function has a holder with a key: its row has
/// the ordinary route and holds nothing. Nothing is published then, as for both
/// with the switch off.
#[test]
fn wp857_limit_a_call_in_a_read_only_static_assert_holds_its_function() {
    let _back_out = back_out::back_out();
    let dep = "#pragma once
namespace mason {}
namespace dep { struct Any { template <class T> constexpr Any(const T &) {} }; }
";
    let header = "#pragma once
#include \"dep/p.h\"
namespace llvm {
class Loc { public: friend int hash_value(const Loc &); constexpr Loc(int) {} };
int hash_value(const Loc &);
int any(dep::Any);
inline int other(int x) { return x + 1; }
}
";
    let assertion = "#pragma once
namespace llvm { static_assert(sizeof(any(Loc(1))) == sizeof(int), \"\"); }
";
    let member = "#pragma once
namespace llvm { struct Fixed { int go() { return sizeof(any(Loc(1))); } }; }
";
    let main = "#include \"h.h\"
#include \"dep/fixed.h\"
int llvm::hash_value(const Loc &) { return 1; }
int main() { return llvm::other(1) == 2 && hash_value(llvm::Loc(1)) == 1 ? 0 : 1; }
";
    let any = "llvm::any(dep::Any)";
    for standard in SINCE_17 {
        let files =
            |fixed| [("dep/p.h", dep), ("h.h", header), ("dep/fixed.h", fixed), ("m.cpp", main)];
        let on = run("ro-assert", &files(assertion), STAY_LOC, true, standard);
        let stayers = vec!["llvm::Loc", any, "llvm::hash_value(const llvm::Loc &)"];
        let end = End { stop: "refusal_free", stayers, movers: 1, plans: 1, judgments: 1 };
        assert_eq!(on.end(), end, "{}", on.out);
        assert_eq!(on.reached(), [format!("1: {any} < llvm::Loc")], "{}", on.out);

        for (tag, fixed, on) in [
            ("ro-assert", assertion, false),
            ("ro-member", member, true),
            ("ro-member", member, false),
        ] {
            let ran = run(tag, &files(fixed), STAY_LOC, on, standard);
            let end = ran.end();
            assert_eq!((end.stop, end.movers), ("base_verified", 0), "{tag} {on}: {}", ran.out);
            assert!(ran.reached().is_empty(), "{tag} {on}: {}", ran.out);
        }
    }
}

/// LIMIT. `t + 1` depends on `T`, and the only instance, with `int`, picks no
/// function. So `operator+` has only the row of a candidate here too, with its
/// ordinary route (`h_dep`), and is not held although `Keep` stays. It moves, with
/// the switch on and off: only the set of `t + 1` differs in the row of `add`, and
/// the compiled code, which is equal, decides about the reader (WP-875).
#[test]
fn wp857_limit_an_operator_on_dependent_operands_that_no_instance_picks_is_not_held() {
    let _back_out = back_out::back_out();
    let header = "namespace dep { struct P { int n; }; }
namespace llvm { inline int operator+(const dep::P &p, int x) { return p.n + x; }
class Loc { public: friend int hash_value(const Loc &); };
int hash_value(const Loc &);
class Keep { public: template <class T> int add(T t) { return t + 1; } friend int hash_value(const Loc &); };
inline int other(int x) { return x + 1; } }
";
    let main = "#include \"x.h\"
int llvm::hash_value(const Loc &) { return 1; }
int main() { return llvm::other(1) == 2 && llvm::Keep().add(1) == 2 ? 0 : 1; }
";
    let files = [("x.h", header), ("m.cpp", main)];
    for standard in SINCE_17 {
        for on in [true, false] {
            let ran = run("no-pick", &files, STAY_LOC, on, standard);
            let end = ran.end();
            assert_eq!((end.stop, end.movers), ("refusal_free", 2), "{}", ran.out);
            let stayers = ["llvm::Keep", "llvm::Loc", "llvm::hash_value(const llvm::Loc &)"];
            assert_eq!(end.stayers, stayers, "{}", ran.out);
            assert!(ran.reached().is_empty(), "{}", ran.out);
        }
    }
}
