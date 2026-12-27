//! What the comparison of the emitted code adds to a ladder run
//! (`spec/landed/migrate/WP-713.md`). In the first two tests no name of the
//! image selects anything else: verify accepts it, and the ordinary mode,
//! which has no comparison, publishes it.

use std::collections::BTreeSet;

use super::built::{gcc, gcc_13, with_linker};
use super::wp438_judge::{run_configured, run_text};
use super::wp463_ladders::rows;
use super::wp584_compilers::{code_at, published};
use super::wp630_flipped_value::{findings_of, hand_report};
use super::*;

pub(super) const LADDERS: [&str; 2] = ["--site-ladders", "--judged-control"];
pub(super) const STANDARDS: [&str; 2] = ["c++20", "c++23"];
const BY_OUTCOME: &str = "verified_by_outcome";
const SAID: &str = "the compiler emits something else";
/// No program of this name exists.
pub(super) const ABSENT: &str = "/nowhere/bin/clang++-19";

/// The compiler of the database and how to build with it.
pub(super) struct Compiler {
    pub name: &'static str,
    pub path: PathBuf,
    pub build: Box<dyn Fn() -> std::process::Command>,
}

pub(super) fn clang() -> Compiler {
    let path = oracle::oracle().as_command_word().to_owned();
    Compiler { name: "clang", path, build: Box::new(|| oracle::oracle().link()) }
}

/// GCC 14, which the gate has, and GCC 13 where it is installed.
pub(super) fn gccs(what: &str) -> Vec<Compiler> {
    let of = |name, gcc: oracle::Subject| Compiler {
        name,
        path: gcc.path().to_owned(),
        build: Box::new(move || with_linker(&gcc)),
    };
    let old = gcc_13(what).map(|gcc| of("gcc-13", gcc));
    old.into_iter().chain(gcc(what).map(|gcc| of("gcc-14", gcc))).collect()
}

/// Sets the first word of every command.
pub(super) fn compiled_by(db: &Path, compiler: &str) {
    let own = format!("[\"{}\"", oracle::oracle().as_command_word().display());
    let raw = fs::read_to_string(db).unwrap();
    assert!(raw.contains(&own), "{raw}");
    fs::write(db, raw.replace(&own, &format!("[\"{compiler}\""))).unwrap();
}

pub(super) struct Program<'a> {
    pub tag: &'a str,
    pub dep: &'a str,
    pub main: &'a str,
}

impl Program<'_> {
    /// A run whose database names `compiler`. `mode` is empty for the
    /// ordinary mode.
    fn run(&self, compiler: &Compiler, standard: &str, mode: &str) -> Ran {
        self.run_with(compiler, standard, mode, &[])
    }

    /// The same with `flags` in the command.
    pub fn run_with(&self, compiler: &Compiler, standard: &str, mode: &str, flags: &[&str]) -> Ran {
        let tag = format!("{}{}", self.tag, flags.concat());
        let at = format!("wp713-{tag}-{}-{standard}{mode}", compiler.name);
        let root = test_root(&at);
        let options: &[&str] = if mode.is_empty() { &[] } else { &[mode] };
        let extra = [("dep/dep.h", self.dep)];
        let main = format!("#include \"dep/dep.h\"\n{}", self.main);
        let summary = run_configured(&root, "40", &main, "", &extra, options, |db| {
            compiled_by(db, compiler.path.to_str().unwrap());
            let raw = fs::read_to_string(db).unwrap();
            let options = [&[&*format!("-std={standard}")], flags].concat().join("\",\"");
            fs::write(db, raw.replace("-std=c++20", &options)).unwrap();
        });
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        let said = fs::read_to_string(root.join("summary.json")).unwrap();
        Ran { at, root, summary, patch, said }
    }
}

pub(super) struct Ran {
    pub at: String,
    pub root: case_scratch::Scratch,
    pub summary: Value,
    pub patch: String,
    pub said: String,
}

impl Ran {
    /// The program is published, and returns `values` before and after.
    pub fn published(&self, compiler: &Compiler, standard: &str, values: [i32; 2]) {
        let at = format!("{}, built by {}", self.at, compiler.name);
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("refusal_free"), "{at}");
        assert!(self.patch.contains("namespace acme"), "{at}: {}", self.patch);
        let files = [self.root.join("src/m.cpp"), published(&self.root)];
        for (file, value) in files.iter().zip(values) {
            let code = code_at(standard, &self.root, (compiler.build)(), file);
            assert_eq!(code, Some(value), "{at}: {}", file.display());
        }
    }

    /// The difference is not in `any`, which only gives the source a symbol.
    pub fn not_any(&self, reader: &Value) {
        let first = get_str(reader, "first").unwrap_or_default();
        assert!(!first.starts_with("_Z3any"), "{}: {reader:?}", self.at);
    }

    /// The image is refused, since it has `name`, for which there is no name.
    /// With the judged control only what `name` names stays, if the judge finds
    /// a unit in it, and otherwise all `units` that the reader reads.
    fn no_name(
        &self,
        compiler: &Compiler,
        standard: &str,
        mode: &str,
        name: &str,
        units: [u64; 2],
    ) {
        let at = &self.at;
        let [reader] = rows(&self.summary, "unconfirmed") else { panic!("{}", self.said) };
        let why = get_str(reader, "reason").unwrap();
        assert!(why.ends_with("the front end has no name for the symbol"), "{at}: {why}");
        let first = get_str(reader, "first").unwrap();
        assert!(first.starts_with(name), "{at}: {first}");
        if mode == "--judged-control" {
            let held = ["named_movers", "held_movers"].map(|key| get_u64(reader, key));
            assert_eq!(held, units.map(Some), "{at}: {reader:?}");
            if units[1] == 0 {
                assert_eq!(get_str(reader, "now"), Some("equal"), "{at}: {reader:?}");
                self.published(compiler, standard, [7, 7]);
            } else {
                assert_eq!(get_str(reader, "now"), Some("unchanged"), "{at}: {reader:?}");
                assert_eq!(self.patch, "", "{at}");
            }
        } else {
            assert_eq!(self.patch, "", "{at}");
            assert_eq!(get_str(reader, "now"), Some("refused"), "{at}: {reader:?}");
        }
    }

    /// Nothing is published: verify accepts the reader, as `level` says, and
    /// the comparison refuses it. The order at start-up names no unit, so
    /// the judged control keeps all that the reader reads.
    fn refused(&self, mode: &str, level: &str) {
        self.refused_holding(mode, level, 1);
    }

    /// Nothing is published, and the reason of the one reader has `what`.
    fn refused_for(&self, what: &str) {
        assert_eq!(self.patch, "", "{}", self.at);
        let [reader] = rows(&self.summary, "unconfirmed") else { panic!("{}", self.said) };
        let why = get_str(reader, "reason").unwrap();
        assert!(why.contains(what), "{}: {why}", self.at);
    }

    /// The same, where `units` move in the reader's file.
    fn refused_holding(&self, mode: &str, level: &str, units: u64) {
        let judged = mode == "--judged-control";
        let stop = if judged { "base_verified" } else { "reader_not_accepted" };
        assert_eq!(get_str(&self.summary, "stop_reason"), Some(stop), "{}", self.at);
        assert_eq!(self.patch, "", "{}", self.at);
        let [reader] = rows(&self.summary, "unconfirmed") else { panic!("{}", self.said) };
        let now = if judged { "unchanged" } else { "refused" };
        for (key, value) in [("verify", level), ("now", now)] {
            assert_eq!(get_str(reader, key), Some(value), "{}: {reader:?}", self.at);
        }
        assert!(get_str(reader, "reason").unwrap().contains(SAID), "{}: {reader:?}", self.at);
        self.not_any(reader);
        let held = ["named_movers", "held_movers"].map(|key| get_u64(reader, key));
        assert_eq!(
            held,
            [Some(0), Some(if judged { units } else { 0 })],
            "{}: {reader:?}",
            self.at
        );
    }
}

/// §1: a wrong image that every record of names and types calls equal. The
/// class moves, and an overload beside it in its new namespace makes the
/// compiler instantiate one of two templates earlier: their variables are
/// initialised in the other order. Both compilers build the wrong value. The
/// second program is one that verify accepts strictly.
#[test]
fn wp713_an_image_that_changes_the_start_up_order_is_refused() {
    let common = "
template <class T, class U> struct second { using type = U; };
template <class T> T &&value();
template <bool B> struct holds { using type = int; };
inline int n = 7;
template <class T> struct S { static int v; };
template <class T> int S<T>::v = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> int vt = (n = sizeof(T) == 4 ? 50 : 7);
template <class T> auto touch() { return &vt<T>; }
template <class T> struct Other { };
int hit(...);
int hit(const Other<int> &);
";
    let member = "template <class T> struct K {
  static constexpr int *p = &S<typename second<T, long>::type>::v;
  char c[p ? 1 : 2];
};
";
    let variable = "template <class T> struct K {
  char c[sizeof(touch<typename second<T, long>::type>())];
};
";
    let declared = "namespace acme { int hit(const K<int> &); }\n";
    let defined = "namespace acme { inline constexpr int hit(const K<int> &) { return 1; } }\n";
    let found = "template <class T> auto q(T) -> holds<(requires (T t) { hit(t); })>;
template <class T> concept C = requires (T t) { q(t); };
";
    let size = "template <class U> constexpr int size = sizeof(hit(value<U>()));
struct M { M(); template <class U> requires (size<U> == 77) M(const U &); };
template <class T> concept C = !requires (T t) { M(t); };
";
    let class = "namespace legacy { struct E { int v; }; }\n";
    let check = "static_assert(C<legacy::E>);\n";
    let plain = "inline int q = sizeof(hit(legacy::E{}));\n";
    let of_member = "int *a = &S<int>::v;\nint *b = &S<long>::v;\n";
    let of_variable = "int *a = &vt<int>;\nint *b = &vt<long>;\n";
    let last = "int z = sizeof(K<int>);\nint main() { return n; }\n";
    let programs = [
        ("constructor", [member, size, declared], [check, of_member]),
        ("plain-call", [member, "", declared], [plain, of_member]),
        ("return-member", [member, found, defined], [check, of_member]),
        ("return-variable", [variable, found, defined], [check, of_variable]),
    ];
    let mut compilers = gccs("the order at start-up");
    compilers.push(clang());
    for (tag, dep, main) in programs {
        let dep = format!("#pragma once\n{common}{}", dep.concat());
        let main = format!("{class}{}{last}", main.concat());
        let program = Program { tag, dep: &dep, main: &main };
        for compiler in &compilers {
            for standard in STANDARDS {
                // KNOWN WRONG: a run without ladders has no comparison.
                let ran = program.run(compiler, standard, "");
                ran.published(compiler, standard, [7, 50]);
                for mode in LADDERS {
                    let level = if tag == "plain-call" { "verified" } else { BY_OUTCOME };
                    program.run(compiler, standard, mode).refused(mode, level);
                }
            }
        }
    }
}

/// §1 and §5: GCC accepts the operand of `alignof` that Clang refuses, and
/// goes on to `hit(t)`, so only GCC instantiates `S<int>` earlier in the
/// image. The compiler of the database decides: with GCC the image is
/// refused, with Clang it is published and keeps its value there.
#[test]
fn wp713_the_compiler_of_the_database_decides() {
    let dep = "#pragma once
inline int n = 7;
template <class T> struct S { static int v; };
template <class T> int S<T>::v = (n = sizeof(T) == 4 ? 7 : 50);
template <class T> struct K { char c[&S<T>::v ? 1 : 2]; };
template <class T> struct Id { using type = T; };
namespace acme { int hit(const K<int> &); }
template <class T> concept C =
    requires (T t) { alignof(typename Id<int(T)>::type); hit(t); };
";
    let main = "namespace legacy { struct E { int v; }; }
bool q = C<legacy::E>;
int *b = &S<long>::v;
int *a = &S<int>::v;
int main() { return n; }
";
    let program = Program { tag: "goes-on", dep, main };
    let gccs = gccs("a requirement that only GCC accepts");
    for standard in STANDARDS {
        for gcc in &gccs {
            for mode in LADDERS {
                program.run(gcc, standard, mode).refused(mode, BY_OUTCOME);
            }
            // KNOWN WRONG: a run without ladders has no comparison.
            program.run(gcc, standard, "").published(gcc, standard, [7, 50]);
        }
        for mode in LADDERS {
            let ran = program.run(&clang(), standard, mode);
            ran.published(&clang(), standard, [7, 7]);
            // The limit that §5 states: GCC builds another program of it.
            for gcc in &gccs {
                ran.published(gcc, standard, [7, 50]);
            }
        }
    }
}

/// §3: templates put an object each into one section, and the program reads the
/// section from its start. In the image an overload beside the moved class has
/// one of them instantiated earlier, in the middle of the section: the objects
/// are the same and stand in another order. Without the overload the image is
/// right. g++ 13 drops the attribute from all that a template makes, so it has
/// no such section and is left out here. The unit tests of the comparison hold
/// the rule for every compiler.
#[test]
fn wp713_another_order_in_a_section_with_a_name_is_refused() {
    let dep = "#pragma once
template <class T, class U> struct Second { using type = U; };
template <class T> using Early = typename Second<T, long>::type;
template <class T> struct St { __attribute__((section(\"regset\"), used)) static int v; };
template <class T> int St<T>::v = sizeof(T) == 1 ? 1 : sizeof(T) == 2 ? 2 : sizeof(T) == 4 ? 7 : 50;
extern int __start_regset[];
template <class T> struct K { static constexpr int *p = &St<Early<T>>::v; char c[p ? 1 : 2]; };
struct B {};
constexpr int hit(const B &) { return 1; }
namespace OTHER { constexpr int hit(const K<int> &) { return 1; } }
";
    let main = "int *zeroth = &St<char>::v;
namespace legacy { struct E : B { int v; }; }
int x = hit(legacy::E{}) * 0;
int *first = &St<int>::v;
int *second = &St<long>::v;
int size = sizeof(K<int>);
int *last = &St<short>::v;
int main() { return __start_regset[1]; }
";
    let [right, wrong] = ["other", "acme"].map(|space| dep.replace("OTHER", space));
    let right = Program { tag: "section-right", dep: &right, main };
    let wrong = Program { tag: "section-wrong", dep: &wrong, main };
    let gccs = gccs("the order in a section with a name");
    for compiler in gccs.iter().filter(|gcc| gcc.name != "gcc-13") {
        for standard in STANDARDS {
            for flags in [&[][..], &["-O2"]] {
                for mode in LADDERS {
                    let ran = right.run_with(compiler, standard, mode, flags);
                    ran.published(compiler, standard, [7, 7]);
                    let ran = wrong.run_with(compiler, standard, mode, flags);
                    ran.refused(mode, "verified");
                    let [reader] = rows(&ran.summary, "unconfirmed") else { unreachable!() };
                    let why = get_str(reader, "reason").unwrap();
                    assert!(why.contains("another place in the section `regset`"), "{why}");
                }
                // KNOWN WRONG: a run without ladders has no comparison.
                let ran = wrong.run_with(compiler, standard, "", flags);
                ran.published(compiler, standard, [7, 50]);
            }
        }
    }
}

/// §4, a limit: the text that a macro makes of its argument follows the move,
/// and the image is right. No changed text is accepted yet, so the reader is
/// held.
#[test]
fn wp713_known_loss_a_text_that_a_macro_makes() {
    let main = "const char *volatile last;
namespace legacy { inline int f(int, int, int) { return 7; } }
#define TRY(x) said(#x, x)
__attribute__((noinline)) static int said(const char *text, int value) {
  last = \"before\";
  last = text;
  last = \"behind\";
  return value;
}
int main() { return TRY(legacy::f(1000, 2000000000, 3)); }
";
    let program = Program { tag: "pool", dep: "", main };
    let mut compilers = gccs("the texts that a macro makes");
    compilers.push(clang());
    for compiler in &compilers {
        for standard in ["c++17", "c++20", "c++23"] {
            for flags in [&["-O2"][..], &["-O2", "-ffunction-sections"]] {
                for mode in LADDERS {
                    let ran = program.run_with(compiler, standard, mode, flags);
                    ran.refused_for("a changed text is not accepted yet");
                }
            }
        }
    }
}

/// Whether `compiler` writes something else for `main` when only the namespace
/// has another name.
fn depends_on_the_name(compiler: &Compiler, standard: &str, main: &str) -> bool {
    let root = test_root(&format!("wp713-only-renamed-{}-{standard}", compiler.name));
    let text = |space: &str| {
        let file = root.join("m.cpp");
        fs::write(&file, main.replace("legacy", space)).unwrap();
        let mut build = (compiler.build)();
        build.args([&format!("-std={standard}"), "-O2", "-fPIC", "-S", "-o"]);
        let out = build.arg(root.join("m.s")).arg(&file).output().unwrap();
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let text = fs::read_to_string(root.join("m.s")).unwrap();
        text.replace(&format!("{}{space}", space.len()), "?")
    };
    text("legacy") != text("acme")
}

/// §3, a limit: with `-fPIC` g++ orders the stack slots in which it keeps the
/// addresses of `v0` to `v8` by their names. The image is right, and refused.
/// The difference names no unit, so the judged control keeps all of the file
/// back; the option publishes it.
#[test]
fn wp713_known_loss_stack_slots_in_the_order_of_names() {
    let main = "namespace legacy { int v0 = 7, v1, v2, v3, v4, v5, v6, v7, v8; }
int sum = 0;
__attribute__((noipa)) void use(int *at) { sum += *at; }
__attribute__((noipa)) bool more() { return sum != 0; }
void f() {
  if (more()) {
    use(&legacy::v0); use(&legacy::v1); use(&legacy::v2); use(&legacy::v3); use(&legacy::v4);
    use(&legacy::v5); use(&legacy::v6); use(&legacy::v7); use(&legacy::v8);
  }
  use(&legacy::v0); use(&legacy::v1); use(&legacy::v2); use(&legacy::v3); use(&legacy::v4);
  use(&legacy::v5); use(&legacy::v6); use(&legacy::v7); use(&legacy::v8);
}
int main() { f(); return sum; }
";
    let flags = ["-O2", "-fPIC"];
    let program = Program { tag: "slots", dep: "", main };
    for compiler in gccs("stack slots in the order of names") {
        for standard in ["c++17", "c++20", "c++23"] {
            if !depends_on_the_name(&compiler, standard, main) {
                eprintln!("skipped: {} orders the slots alike in {standard}", compiler.name);
                continue;
            }
            for mode in LADDERS {
                let ran = program.run_with(&compiler, standard, mode, &flags);
                ran.refused_holding(mode, "verified", 9);
                let [reader] = rows(&ran.summary, "unconfirmed") else { unreachable!() };
                let why = get_str(reader, "reason").unwrap();
                assert!(why.contains("(%rsp)"), "{}: {why}", ran.at);
            }
            let root = test_root(&format!("wp713-slots-released-{}-{standard}", compiler.name));
            let file = root.join("src/m.cpp");
            let release = format!("--publish-unconfirmed={}", file.display());
            let options = ["--judged-control", &release];
            let (code, said) = run_text(&root, "20", main, "", &[], (&options, standard), |db| {
                compiled_by(db, compiler.path.to_str().unwrap());
                let raw = fs::read_to_string(db).unwrap();
                fs::write(db, raw.replace("\"-c\"", "\"-O2\", \"-fPIC\", \"-c\"")).unwrap();
            });
            assert_eq!(code, 5, "{said}");
            for file in [file, published(&root)] {
                let mut build = (compiler.build)();
                build.args(flags);
                assert_eq!(code_at(standard, &root, build, &file), Some(7), "{said}");
            }
        }
    }
}

/// §1: verify cannot decide five rows of this program, and they are equal in
/// both images. GCC takes the explicit constructor that `acme::k` brings for a
/// second candidate, and the value changes from 7 to 50. Clang does not take
/// it, and its value stays 7. So equal is no answer: no run that compares
/// accepts the reader, with either compiler, whatever it is told about its
/// compiler, its reader or its store, and neither does `slip verify`. Only what
/// a compiler emits may ever accept such rows.
#[test]
fn wp713_undecided_rows_that_are_equal_are_accepted_nowhere() {
    let dep = "#pragma once
struct X { explicit constexpr X() {} };
struct Y { };
struct B { };
constexpr int k(Y, const B &) { return 7; }
namespace legacy { }
namespace acme { constexpr int k(X, const B &) { return 9; } }
";
    let main = "namespace legacy { struct E : B { int v; }; }
template <class T> T &&dv();
template <class F, class A, class L, class = decltype(dv<F>()(dv<A>()))>
constexpr int can(L, int) { return 7; }
template <class F, class A, class L> constexpr int can(L, long) { return 50; }
constexpr auto t = [](auto x) -> decltype(k({}, x), char()) { return 0; };
int main() {
  char a[([] { struct L { }; return can<decltype(t), legacy::E, L>(L{}, 0); }())];
  return sizeof a;
}
";
    let program = Program { tag: "equal-rows", dep, main };
    let mut compilers = gccs("rows that verify cannot decide");
    compilers.push(clang());
    let source = format!("#include \"dep/dep.h\"\n{main}");
    for standard in STANDARDS {
        for compiler in &compilers {
            // KNOWN WRONG: a run without ladders publishes what verify cannot
            // decide, and lists it.
            let ran = program.run(compiler, standard, "");
            let after = if compiler.name == "clang" { 7 } else { 50 };
            ran.published(compiler, standard, [7, after]);
            let Some(round) = rows(&ran.summary, "rounds").last() else { panic!("{}", ran.said) };
            let gate = get_field(round, "publication").unwrap();
            assert_eq!(get_u64(gate, "unverified"), Some(1), "{}", ran.at);
            for mode in LADDERS {
                let ran = program.run(compiler, standard, mode);
                let stop = if mode == LADDERS[1] { "base_verified" } else { "reader_not_accepted" };
                assert_eq!(get_str(&ran.summary, "stop_reason"), Some(stop), "{}", ran.at);
                assert_eq!(ran.patch, "", "{}", ran.at);
                // Verify cannot decide it, and the compiler does not release
                // it (WP-794). Clang emits no name that moves.
                // Which instruction differs first is the machine's: a constant
                // of the program, or the size of the frame.
                let (reason, end) = if compiler.name == "clang" {
                    ("the compiler emits nothing that is written with a moved name", "undecided")
                } else {
                    ("the compiler emits something else: ", "refused")
                };
                let end = if mode == LADDERS[1] { "unchanged" } else { end };
                let [row] = rows(&ran.summary, "unconfirmed") else { panic!("{}", ran.said) };
                let said = ["verify", "now"].map(|name| get_str(row, name));
                assert_eq!(said, [Some("unverified"), Some(end)], "{}", ran.at);
                let why = get_str(row, "reason").unwrap();
                assert!(why.starts_with(reason), "{}: {why}", ran.at);
                assert_eq!(get_field(row, "release"), Some(&Value::Null), "{}", ran.at);
            }
        }
        let tag = format!("equal-rows-{standard}");
        let others: Vec<_> = gcc("rows that verify cannot decide").into_iter().collect();
        let (report, values) = hand_report(&others, &tag, standard, &source, dep);
        let (by_clang, by_gcc) = values.split_last().unwrap();
        assert!(*by_clang == 7 && by_gcc.iter().all(|v| *v == 50), "{tag}: {values:?}");
        assert_eq!(get_str(&report, "verdict"), Some("not_verified"), "{tag}");
        let by_outcome = get_field(&report, "observers")
            .and_then(|observers| get_u64(observers, "verified_by_outcome"));
        let findings = findings_of(&report);
        assert_eq!((by_outcome, findings.len()), (Some(0), 5), "{tag}: {findings:?}");
        let undecided = |f: &String| f.contains("indeterminate ");
        assert!(findings.iter().all(undecided), "{tag}: {findings:?}");

        for mode in LADDERS {
            let root = test_root(&format!("wp713-equal-rows-{standard}{mode}-options"));
            let file = root.join("src/m.cpp");
            let released = format!("--publish-unconfirmed={}", file.display());
            let missing = format!("--allow-not-compiled={ABSENT}");
            let fails = format!("{ABSENT}={}", failing(&root).display());
            let clang = oracle::oracle().as_command_word().to_str().unwrap();
            // The second run has the store of the first.
            let mut runs: Vec<_> = compilers[..compilers.len() - 1]
                .iter()
                .map(|gcc| (vec![mode, &released], gcc.path.to_str().unwrap()))
                .collect();
            runs.extend([
                (vec![mode, &released], clang),
                (vec![mode, &released], clang),
                (vec![mode, &missing], ABSENT),
                (vec![mode, &missing, &released], ABSENT),
                (vec![mode, "--compiler", &fails], ABSENT),
                (vec![mode, "--compiler", &fails, &released], ABSENT),
            ]);
            for (options, compiler) in runs {
                let extra = [("dep/dep.h", dep)];
                let configure = |db: &Path| compiled_by(db, compiler);
                let options = (&options[..], standard);
                let (code, said) = run_text(&root, "20", &source, "", &extra, options, configure);
                let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                assert_eq!((code, &*patch), (0, ""), "{standard}{mode} {compiler}: {said}");
                assert!(!said.contains("NOT CONFIRMED"), "{standard}{mode} {compiler}: {said}");
            }
        }
    }
}

/// `other::It` has a `!=` with one conversion, and `legacy` one without.
const RANGE: &str = "#pragma once
namespace other {
struct It { const int *p; };
struct Any { It i; Any(It x) : i(x) {} };
inline bool operator!=(It a, Any b) { return a.p + 1 != b.i.p; }
inline It &operator++(It &a) { ++a.p; return a; }
inline int operator*(It a) { return *a.p; }
struct R {
  int d[3] = {1, 2, 4};
  It begin() const { return {d}; }
  It end() const { return {d + 3}; }
};
}
namespace legacy { inline bool operator!=(other::It a, other::It b) { return a.p != b.p; } }
";
/// `any` calls the function that the wrong image finds: see
/// [`wp713_limit_a_function_that_only_the_image_calls_has_no_name`].
const SUMMED: &str = "namespace legacy {
inline constexpr auto sum = [](const auto &q) { int s = 0; for (int v : q) s += v; return s; };
int run() { return sum(other::R()); }
}
bool any(other::It a) { return a != other::Any(a); }
";

/// §2, a limit: the wrong image calls a function that the source calls nowhere
/// and that no rule touches. The front end's names leave such a one out, so the
/// image is refused for a missing name and not for what it does. A right image
/// would be held too. None is known: in 300 generated programs with g++ 13 and 14
/// and Clang, `-O1` to `-O3` and `-Os`, the rename changed nothing in which of the
/// functions that stay have a symbol.
#[test]
fn wp713_limit_a_function_that_only_the_image_calls_has_no_name() {
    let which = "namespace legacy {
namespace v1 { struct S { int v; }; }
using namespace v1;
}
inline int which(legacy::v1::S *) { return 13; }
inline int which(void *) { return 11; }
int main() { struct legacy::S *p = nullptr; return which(p); }
";
    let dep = OTHER_TYPE;
    let sum = SUMMED.replace("bool any(other::It a) { return a != other::Any(a); }\n", "");
    assert_ne!(sum, SUMMED);
    let sum = format!("{sum}int main() {{ return legacy::run(); }}\n");
    let gccs = gccs("a function that only the image calls");
    let clang = [clang()];
    // Clang does not compile the first two and reads the third otherwise, g++
    // the other way round.
    let alike = format!("{ALIKE}{OTHER_TYPE}");
    let one = "cannot be compared: the symbol is in one text only";
    let no = "cannot be compared: the front end has no name for the symbol";
    let programs = [
        (Program { tag: "only-image", dep, main: which }, &gccs[..], one),
        (Program { tag: "only-image-alike", dep: &alike, main: ALIKE_MAIN }, &gccs[..], no),
        (Program { tag: "only-image-for", dep: RANGE, main: &sum }, &clang[..], one),
    ];
    for (program, compilers, reason) in programs {
        for compiler in compilers {
            for standard in STANDARDS {
                let ran = program.run_with(compiler, standard, LADDERS[0], &["-O0"]);
                let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}", ran.said) };
                let why = get_str(reader, "reason").unwrap();
                assert!(why.contains(reason), "{}: {why}", ran.at);
                assert_eq!(ran.patch, "", "{}", ran.at);
            }
        }
    }
}

/// §1: a hole of verify that the comparison closes. The generic lambda stays
/// and its caller moves. Clang then finds the other `operator!=` for the
/// range-based `for`, which stops one element early: 7 becomes 3. No record
/// shows it, and verify accepts the reader strictly. GCC keeps 7, so with GCC
/// in the database the same image is right and is published.
#[test]
fn wp713_a_range_for_that_only_clang_reads_otherwise_is_refused() {
    let main = format!("{SUMMED}int main() {{ return legacy::run(); }}\n");
    let program = Program { tag: "range-for", dep: RANGE, main: &main };
    let gccs = gccs("a range-based for in a lambda that stays");
    for standard in ["c++17", "c++20", "c++23"] {
        for mode in LADDERS {
            let ran = program.run(&clang(), standard, mode);
            ran.refused(mode, "verified");
            let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}", ran.said) };
            let first = get_str(reader, "first").unwrap();
            let named = first.starts_with("_ZNK6legacy3sum") && first.contains("clI");
            assert!(named, "{}: {first}", ran.at);
            for gcc in &gccs {
                program.run(gcc, standard, mode).published(gcc, standard, [7, 7]);
            }
        }
    }
}

/// §2: a constructor of `std::pair` has its constraint in its name, in one
/// form for C++17 and in another since. `c++filt` reads neither. The name
/// holds a class that moves and one that stays, and it is placed by the front end's name like any other, so the right
/// program is published. The wrong twin has another `!=` in its image, and the
/// reason is that difference and not a name.
#[test]
fn wp713_a_constrained_constructor_is_placed_by_its_name() {
    let pair = "#include <utility>
namespace dep { struct Ref { const char *p = nullptr; unsigned long n = 0; }; }
";
    let dep = format!("{RANGE}{pair}");
    let class = "namespace legacy { struct Loc { unsigned id = 7; }; }
";
    let right =
        format!("{class}int main() {{ std::pair<legacy::Loc, dep::Ref> p; return p.first.id; }}\n");
    let wrong = format!(
        "{class}{SUMMED}int main() {{
  std::pair<legacy::Loc, dep::Ref> p;
  return legacy::run() - 7 + p.first.id;
}}
"
    );
    for standard in ["c++17", "c++20", "c++23"] {
        for mode in LADDERS {
            let right = Program { tag: "constrained", dep: &dep, main: &right };
            let ran = right.run_with(&clang(), standard, mode, &["-O0"]);
            ran.published(&clang(), standard, [7, 7]);
            let wrong = Program { tag: "constrained-wrong", dep: &dep, main: &wrong };
            let ran = wrong.run_with(&clang(), standard, mode, &["-O0"]);
            let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}", ran.said) };
            assert!(get_str(reader, "reason").unwrap().contains(SAID), "{}: {reader:?}", ran.at);
            ran.not_any(reader);
        }
    }
}

/// §3: with `-fPIC` g++ gives a function that calls itself a second, local name,
/// `walk.localalias`. No other file sees it and the front end does not know it.
/// The right image is published. In the wrong one the call in `main` goes to the
/// other `which`, as in the test below, and the reason is that and not the name.
#[test]
fn wp713_a_function_that_calls_itself_by_a_local_name_is_compared() {
    let walk = "namespace legacy {
namespace v1 { struct S { int v; }; }
using namespace v1;
int walk(int n, int v) { return n < 2 ? v : walk(n - 1, v) - walk(n - 2, v) + walk(n / 2, v); }
}
int which(legacy::v1::S *) { return 7; }
int which(void *) { return 50; }
int main() { struct legacy::S *p = nullptr; return legacy::walk(1, which(p)); }
";
    let other = "namespace acme { namespace { typedef int S; } }\n";
    let flags = ["-O2", "-fPIC"];
    for gcc in gccs("a function that calls itself with -fPIC") {
        for standard in STANDARDS {
            for mode in LADDERS {
                let right = Program { tag: "calls-itself", dep: "", main: walk };
                let ran = right.run_with(&gcc, standard, mode, &flags);
                ran.published(&gcc, standard, [7, 7]);
                let mut compile = (gcc.build)();
                compile.args(flags).arg(format!("-std={standard}")).args(["-S", "-o", "-"]);
                let text = compile.arg(ran.root.join("src/m.cpp")).output().unwrap().stdout;
                let text = String::from_utf8(text).unwrap();
                assert!(text.contains(".set\t_ZN6legacy4walkEii.localalias"), "{}", ran.at);
                let wrong = Program { tag: "calls-itself-wrong", dep: other, main: walk };
                let ran = wrong.run_with(&gcc, standard, mode, &flags);
                let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}", ran.said) };
                let why = get_str(reader, "reason").unwrap();
                assert!(why.contains(SAID), "{}: {why}", ran.at);
                assert_eq!(ran.patch, "", "{}", ran.at);
            }
        }
    }
}

/// §1: in the image `acme::S` is the class by a directive and the `int` of an
/// unnamed namespace. Clang refuses `struct acme::S` there, and g++ takes the
/// `int` without a message, so the call goes to the other `which`.
///
/// This test rests on the front end, which accepts that image too. Once it
/// does not, verify refuses the reader first: then the two answers change, and
/// nothing wrong is published with ladders before and after. The comparison
/// alone has the program in `emitted::judge`, with an image written by hand.
#[test]
fn wp713_a_name_that_only_gcc_reads_as_another_type_is_refused() {
    let dep = "namespace acme { namespace { typedef int S; } }\n";
    let main = "namespace legacy {
namespace v1 { struct S { int v; }; }
using namespace v1;
}
int which(legacy::v1::S *) { return 7; }
int which(void *) { return 50; }
int main() { struct legacy::S *p = nullptr; return which(p); }
";
    let program = Program { tag: "other-type", dep, main };
    for compiler in gccs("a class behind a name of an unnamed namespace") {
        for standard in ["c++17", "c++20", "c++23"] {
            for mode in LADDERS {
                let ran = program.run(&compiler, standard, mode);
                ran.refused(mode, "verified");
                let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}", ran.said) };
                let why = get_str(reader, "reason").unwrap();
                // The instruction before the name is another on each machine.
                for call in [" _Z5whichPN4acme2v11SE` became `", " _Z5whichPv`"] {
                    assert!(why.contains(call), "{}: {why}", ran.at);
                }
            }
            // KNOWN WRONG: a run without ladders has no comparison.
            program.run(&compiler, standard, "").published(&compiler, standard, [7, 50]);
        }
    }
}

/// Two templates that a demangler prints alike, both `int f<int>(int)`. The
/// first gives 7 and the second 50.
const ALIKE: &str = "template <class T> __attribute__((noipa)) int f(T) { return 7; }
template <class T> __attribute__((noipa)) int f(int) { return 50; }
";
const ALIKE_MAIN: &str = "namespace legacy {
namespace v1 { struct S { int v; }; }
using namespace v1;
}
char kind(legacy::v1::S *);
long kind(void *);
int main() {
  struct legacy::S *p = nullptr;
  if constexpr (sizeof(kind(p)) == 1) return f(1);
  else return f<int>(1);
}
";
const OTHER_TYPE: &str = "namespace acme { namespace { typedef int S; } }\n";

/// §2: a symbol is its bytes. The image calls the other of two functions that
/// a demangler prints alike, and is refused for that call. Without the other
/// type the image is right and is published.
#[test]
fn wp713_a_call_of_a_template_that_prints_alike_is_refused() {
    let main = format!("int any(int n) {{ return f(n) + f<int>(n); }}\n{ALIKE_MAIN}");
    let (wrong, right) = (format!("{ALIKE}{OTHER_TYPE}"), ALIKE);
    for compiler in gccs("two templates that print alike") {
        for standard in STANDARDS {
            let program = Program { tag: "alike", dep: &wrong, main: &main };
            for mode in LADDERS {
                let ran = program.run(&compiler, standard, mode);
                ran.refused(mode, "verified");
                let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}", ran.said) };
                let why = get_str(reader, "reason").unwrap();
                for call in [" _Z1fIiEiT_` became `", " _Z1fIiEii`"] {
                    assert!(why.contains(call), "{}: {why}", ran.at);
                }
                let twin = Program { tag: "alike-twin", dep: right, main: &main };
                twin.run(&compiler, standard, mode).published(&compiler, standard, [7, 7]);
            }
            // KNOWN WRONG: a run without ladders has no comparison.
            program.run(&compiler, standard, "").published(&compiler, standard, [7, 50]);
        }
    }
}

/// §2, a limit: `h` moves, and its name holds the lambda in `k`, for which the
/// front end gives no name. So this right image is refused by name with g++.
/// With Clang verify keeps `k`, and `h` is published. The image before that,
/// in which `k` moves too, has a row that differs (WP-799): the comparison
/// refuses it and names `k`, the one unit that is named.
#[test]
fn wp713_known_loss_a_name_that_holds_a_lambda() {
    let dep = "namespace acme { constexpr int g(int) { return 1; } }\n";
    let main = "constexpr int g(int) { return 7; }
namespace legacy {
template <auto F> int h() { return F(); }
inline int k() { return h<[] { return g(0); }>(); }
}
int main() { return legacy::k(); }
";
    let program = Program { tag: "unread", dep, main };
    let mut compilers = gccs("a lambda as a template argument");
    compilers.push(clang());
    for standard in STANDARDS {
        for compiler in &compilers {
            // With ladders alone verify keeps the file before anything is compared.
            let mode = "--judged-control";
            let ran = program.run_with(compiler, standard, mode, &["-O0"]);
            if compiler.name == "clang" {
                ran.published(compiler, standard, [7, 7]);
            } else {
                ran.no_name(compiler, standard, mode, "_ZN4acme1hI", [1, 1]);
            }
        }
    }
}

/// §2, a limit: a template declares a variable of the namespace again at block
/// scope, after the first declaration of it. Then it is taken for templated, a
/// proposal for g++ has no row, and this right image is held. The front end's
/// list has the name for clang, and the image is published (WP-852 turned that
/// end). A function declared again so has its
/// name, and the image is published, also with the template first or a plain
/// function in its place.
#[test]
fn wp713_known_loss_a_variable_that_a_template_declares_again() {
    let defined = "int h() { return 3; }\n";
    let templated = "template <class T> int g(T) { int h(); return 4 + h(); }\n";
    let forms = [
        ("again", [defined, templated, ""], None),
        ("again-declared", ["int h();\n", templated, defined], None),
        (
            "again-variable",
            ["int v = 3;\n", "template <class T> int g(T) { extern int v; return 4 + v; }\n", ""],
            Some("_ZN4acme1vE"),
        ),
        ("again-before", [templated, defined, ""], None),
        ("again-plain", [defined, "inline int g(int) { int h(); return 4 + h(); }\n", ""], None),
    ];
    let mut compilers = gccs("a variable that a template declares again");
    compilers.push(clang());
    for (tag, parts, unnamed) in forms {
        let parts = parts.concat();
        let main =
            format!("namespace legacy {{\n{parts}}}\nint main() {{ return legacy::g(0); }}\n");
        let program = Program { tag, dep: "", main: &main };
        for standard in STANDARDS {
            for compiler in &compilers {
                for mode in ["--site-ladders", "--judged-control"] {
                    let ran = program.run_with(compiler, standard, mode, &["-O0"]);
                    match unnamed {
                        Some(name) if compiler.name != "clang" => {
                            ran.no_name(compiler, standard, mode, name, [0, 2]);
                        }
                        // The published value is the same with each compiler.
                        _ => {
                            for builder in &compilers {
                                ran.published(builder, standard, [7, 7]);
                            }
                        }
                    }
                }
            }
        }
    }
}

/// §2 and §3: right images with the tables of classes that move, two lambdas
/// of one type and a function that stays under a given name. Wrong ones, by
/// hand, are in `emitted_module/`.
#[test]
fn wp713_the_tables_of_a_class_and_two_lambdas_are_published() {
    // No header, so that the front end needs no library of the compiler's version.
    let dep = "struct A { virtual int a() { return 1; } virtual ~A() {} };
struct B { virtual int b() { return 2; } };
namespace dep { int r() __asm__(\"_ZN3dep1rEv\"); int r() { return 0; } }
";
    let main = "namespace legacy {
struct S : A, B { int a() override { return 3; } int s = 3; };
struct V : A, virtual B { int a() override { return 4; } };
using F = int (*)(int);
F f() {
  auto a = [](int x) { return x + 1; };
  auto b = [](int x) { return x + 2; };
  (void)b;
  return a;
}
}
A *make(int n) { if (n) return new legacy::S; return new legacy::V; }
int main() {
  A *s = make(1), *v = make(0);
  return s->a() + v->a() + legacy::f()(-1) + dep::r();
}
";
    let program = Program { tag: "tables", dep, main };
    let mut compilers = gccs("the tables of a class");
    compilers.push(clang());
    for standard in STANDARDS {
        for compiler in &compilers {
            for (mode, level) in LADDERS.into_iter().zip(["-O0", "-O2"]) {
                let ran = program.run_with(compiler, standard, mode, &[level]);
                ran.published(compiler, standard, [7, 7]);
            }
        }
    }
}

/// §2, a limit: the front end hands over no name for a thunk, for a table that
/// a constructor uses for a base, for the guard of an inline variable or for
/// the functions of a `thread_local` one, so a right image is refused where
/// such a name changes.
#[test]
fn wp713_limit_what_is_made_for_an_entity_has_no_name() {
    let thunk = "namespace legacy {
struct A { virtual int a() { return 1; } int x = 0; };
struct B { virtual int b() { return 2; } int y = 0; };
struct S : A, B { int b() override { return 7; } };
}
int main() { legacy::S s; legacy::B *b = &s; return b->b(); }
";
    let construction = "struct B { virtual int b() { return 7; } };
struct M : virtual B {};
namespace legacy { struct S : M { int s = 3; }; struct T { int t = 0; }; }
int main() { B *b = new legacy::S; return b->b() + legacy::T().t; }
";
    let variable = |kind: &str| {
        format!(
            "namespace legacy {{\ninline int made() {{ return 7; }}\ninline {kind}int value = made();\n}}\n\
             int main() {{ return legacy::value; }}\n"
        )
    };
    let mut compilers = gccs("a thunk, a table, a guard and a thread_local");
    compilers.push(clang());
    for (tag, main, made, units) in [
        ("thunk", thunk.to_owned(), "_ZThn", [1, 0]),
        ("construction", construction.to_owned(), "_ZTCN4acme", [1, 0]),
        ("guard", variable(""), "_ZGVN4acme", [0, 2]),
        ("thread", variable("thread_local "), "_Z", [0, 2]),
    ] {
        let program = Program { tag, dep: "", main: &main };
        for standard in STANDARDS {
            for compiler in &compilers {
                for mode in LADDERS {
                    let ran = program.run_with(compiler, standard, mode, &["-O0"]);
                    ran.no_name(compiler, standard, mode, made, units);
                }
            }
        }
    }
}

/// §2, a limit: g++ and Clang write a condition of a template in other bytes,
/// and the front end's names are Clang's. So a right image is refused with g++
/// where such a name holds a class that moves, and published with Clang.
#[test]
fn wp713_known_loss_a_condition_in_a_name_with_gcc() {
    let forms = [
        "template <class T, tr::enable_if_t<(sizeof(T) > 1), int> = 0> int f(const T &t)",
        "template <class T> requires(sizeof(T) > 1) int f(const T &t)",
        "template <class T> auto f(const T &t) -> decltype(tr::declval<T>().id)",
        "template <class T> tr::enable_if_t<tr::is_convertible<T, T>::value, int> f(const T &t)",
        "template <class T> tr::enable_if_t<tr::is_convertible_v<T, T>, int> f(const T &t)",
    ];
    let main = "namespace legacy { struct Loc { int id = 7; }; }
int main() { return dep::f(legacy::Loc{}); }
";
    // No header, so that the front end needs no library of the compiler's version.
    let traits = "namespace tr {
template <bool, class T = void> struct enable_if {};
template <class T> struct enable_if<true, T> { using type = T; };
template <bool B, class T = void> using enable_if_t = typename enable_if<B, T>::type;
template <class T> T &&declval() noexcept;
template <class, class> struct is_convertible { static constexpr bool value = true; };
template <class A, class B> inline constexpr bool is_convertible_v = is_convertible<A, B>::value;
}
";
    let mut compilers = gccs("a condition in the name of a template");
    compilers.push(clang());
    for form in forms {
        let dep = format!("{traits}namespace dep {{\n{form} {{ return t.id; }}\n}}\n");
        let program = Program { tag: "condition", dep: &dep, main };
        for standard in STANDARDS {
            for compiler in &compilers {
                let ran = program.run_with(compiler, standard, "--judged-control", &["-O0"]);
                let at = format!("{form}: {}", ran.at);
                if compiler.name == "clang" {
                    ran.published(compiler, standard, [7, 7]);
                    continue;
                }
                assert_eq!(ran.patch, "", "{at}");
                let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}", ran.said) };
                let why = get_str(reader, "reason").unwrap();
                assert!(why.ends_with("the front end has no name for the symbol"), "{at}: {why}");
                let first = get_str(reader, "first").unwrap();
                assert!(first.starts_with("_ZN3dep1fIN4acme3LocE"), "{at}: {first}");
            }
        }
    }
}

pub(super) const RIGHT: &str = "namespace legacy { struct E { int v; }; }
int main() { return legacy::E{7}.v; }
";

/// What a run left behind: its exit code, output, patch and summary.
pub(super) struct Left {
    pub code: i32,
    pub said: String,
    pub patch: String,
    pub summary: Option<Value>,
}

impl Left {
    pub fn summary(&self) -> &Value {
        self.summary.as_ref().unwrap_or_else(|| panic!("no summary: {}", self.said))
    }
}

/// A ladder run with a database that names [`ABSENT`].
fn absent(tag: &str, limit: &str, main: &str, dep: &str, options: &[&str]) -> Left {
    let root = test_root(&format!("wp713-absent-{tag}"));
    let extra = [("dep/dep.h", dep)];
    let options = [&["--site-ladders"], options].concat();
    let options = (&options[..], "c++20");
    let configure = |db: &Path| compiled_by(db, ABSENT);
    let (code, said) = run_text(&root, limit, main, "", &extra, options, configure);
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let summary = fs::read(root.join("summary.json")).ok();
    Left { code, said, patch, summary: summary.map(|s| json::parse(&s).unwrap()) }
}

/// §5 and §6: a command whose compiler is not on the machine ends the run
/// before its work, unless the operator names another program or allows it.
#[test]
fn wp713_a_compiler_that_is_not_there_is_named_or_allowed() {
    let clang = oracle::oracle().as_command_word().display();
    let named = format!("{ABSENT}={clang}");
    let allowed = format!("--allow-not-compiled={ABSENT}");

    let left = absent("neither", "5", RIGHT, "", &[]);
    assert_eq!((left.code, left.patch.as_str()), (3, ""), "{}", left.said);
    assert!(left.summary.is_none() && left.said.contains(ABSENT), "{}", left.said);

    let left = absent("named", "5", RIGHT, "", &["--compiler", &named]);
    assert_eq!(left.code, 0, "{}", left.said);
    assert!(left.patch.contains("namespace acme"), "{}", left.said);
    assert!(!left.patch.contains("NOT COMPILED"), "{}", left.patch);
    let summary = left.summary();
    let [reader] = rows(summary, "emitted") else { panic!("{summary:?}") };
    assert_eq!(get_str(reader, "result"), Some("equal"), "{reader:?}");
    assert!(rows(summary, "not_compiled").is_empty(), "{summary:?}");

    let left = absent("allowed", "5", RIGHT, "", &[&allowed]);
    assert_eq!(left.code, 4, "{}", left.said);
    let line = format!("NOT COMPILED: 1 commands, {ABSENT}");
    assert!(left.patch.starts_with(&format!("{line}\n")), "{}", left.patch);
    assert!(left.patch.contains("namespace acme") && left.said.contains(&line), "{}", left.said);
    let summary = left.summary();
    let [reader] = rows(summary, "emitted") else { panic!("{summary:?}") };
    assert_eq!(get_str(reader, "result"), Some("not compiled"), "{reader:?}");
    let listed = [Value::Str(line)];
    assert_eq!(rows(summary, "not_compiled"), listed, "{summary:?}");

    // It says nothing for a reader that verify does not accept: the class
    // moves to where another function fits better.
    let dep = "namespace acme { template <class T> int hook(T, int) { return 50; } }\n";
    let refused = "#include \"dep/dep.h\"
namespace legacy { struct E { int v; }; template <class T> int hook(T, long) { return 7; }
template <class T> int call(T t) { return hook(t, 0); } }
int main() { return legacy::call(legacy::E{0}); }
";
    let left = absent("refused", "5", refused, dep, &[&allowed]);
    assert_eq!((left.code, left.patch.as_str()), (0, ""), "{}", left.said);
}

/// §9: every reader of the run is counted once: compared, without a changed
/// file, not accepted by verify, or not compiled. The output says the same.
#[test]
fn wp713_the_readers_that_were_not_compared_are_counted() {
    let clang = oracle::oracle().as_command_word().display().to_string();
    let allowed = format!("--allow-not-compiled={ABSENT}");
    // The class moves to where another function fits better.
    let refused = "namespace acme { template <class T> int hook(T, int) { return 50; } }
namespace legacy { struct E { int v; }; template <class T> int hook(T, long) { return 7; }
template <class T> int call(T t) { return hook(t, 0); } }
int refused() { return legacy::call(legacy::E{0}); }
";
    let other = "namespace legacy { int other() { return 0; } }\n";
    let files = [("other.cpp", other), ("plain.cpp", "int plain() { return 0; }\n")];
    let with_refused = [&files[..], &[("refused.cpp", refused)]].concat();
    for (mode, additional, code, expected) in [
        ("--judged-control", &files[..], 4, [3, 1, 1, 0, 1]),
        ("--site-ladders", &files, 4, [3, 1, 1, 0, 1]),
        ("--judged-control", &with_refused, 0, [4, 1, 1, 1, 1]),
    ] {
        let at = format!("wp713-counted-{}{mode}", expected[0]);
        let root = test_root(&at);
        let options = [mode, &allowed];
        // One judgment: nothing is tried after a refusal.
        let run = run_text(&root, "1", RIGHT, "", additional, (&options, "c++20"), |db| {
            let raw = fs::read_to_string(db).unwrap();
            let file = raw.find("other.cpp").unwrap();
            let own = raw[file..].find(&clang).unwrap() + file;
            fs::write(db, format!("{}{ABSENT}{}", &raw[..own], &raw[own + clang.len()..])).unwrap();
        });
        assert_eq!(run.0, code, "{at}: {}", run.1);
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        assert_eq!(patch.is_empty(), code == 0, "{at}: {patch}");
        let summary = json::parse(&fs::read(root.join("summary.json")).unwrap()).unwrap();
        let counts = summary.get("emitted_readers").unwrap();
        let time = ["compiler_cpu_seconds", "seconds"].map(|name| {
            match summary.get("emitted_time").and_then(|time| time.get(name)) {
                Some(Value::Float(seconds)) => *seconds,
                other => panic!("{at}: {name}: {other:?}"),
            }
        });
        assert!(time.iter().all(|seconds| *seconds > 0.0), "{at}: {time:?}");
        let names =
            ["readers", "compared", "no_changed_file", "not_accepted_by_verify", "not_compiled"];
        assert_eq!(names.map(|name| get_u64(counts, name)), expected.map(Some), "{at}: {counts:?}");
        let [readers, compared, unread, unaccepted, missing] = expected;
        assert_eq!(readers, compared + unread + unaccepted + missing);
        let line = format!(
            "compared what is emitted for {compared} of {readers} reader(s); not for {unread} that read no changed file, {unaccepted} that verify does not accept, {missing} not compiled\n"
        );
        assert!(run.1.contains(&line), "{at}: {}", run.1);
    }
}

/// A program in `dir` that has the version of Clang and compiles nothing.
pub(super) fn failing(dir: &Path) -> PathBuf {
    use std::os::unix::fs::PermissionsExt;
    let program = dir.join("c++");
    let clang = oracle::oracle().as_command_word().display();
    let text = format!(
        "#!/bin/sh\ncase \"$*\" in *' -S '*|*' -c '*) echo 'error: out of luck' >&2; exit 1;; esac\n\
         exec {clang} \"$@\"\n"
    );
    fs::write(&program, text).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    program
}

/// §1 and §4: a compiler that fails is no `equal`. Nothing is published, also
/// when no round is left to try, and the reason is what the compiler said.
#[test]
fn wp713_a_compiler_that_fails_accepts_nothing() {
    let root = test_root("wp713-fails");
    let program = failing(&root);
    let named = format!("{ABSENT}={}", program.display());
    for (tag, limit) in [("rounds", "5"), ("last-round", "1")] {
        let left = absent(tag, limit, RIGHT, "", &["--compiler", &named]);
        assert_eq!(left.patch, "", "{tag}: {}", left.said);
        let summary = format!("{:?}", left.summary());
        assert!(summary.contains("out of luck"), "{tag}: {summary}");
    }
}

/// §2: the names of a command are those of its own parse. `a` moves in the
/// one command and is another function in the other, which stays.
#[test]
fn wp713_each_command_has_its_own_names() {
    let dep = "#pragma once
#ifdef NDEBUG
namespace legacy { inline int a() { return 7; } }
#endif
";
    let main = "#include \"dep/dep.h\"
#ifdef NDEBUG
int main() { return legacy::a(); }
#else
namespace legacy { int a() { return 7; } int b() { return a(); } }
int main() { return legacy::b(); }
#endif
";
    for mode in LADDERS {
        let root = test_root(&format!("wp713-own-names{mode}"));
        let extra = [("dep/dep.h", dep)];
        let summary = run_configured(&root, "40", main, "", &extra, &[mode], |db| {
            let raw = fs::read_to_string(db).unwrap();
            let one = raw.trim().trim_start_matches('[').trim_end_matches(']').trim();
            let other = one.replace("\"-c\"", "\"-DNDEBUG\", \"-c\"");
            fs::write(db, format!("[{one},\n{other}]\n")).unwrap();
        });
        let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
        assert!(patch.contains("namespace acme"), "{mode}: {summary:?}");
        if mode == "--site-ladders" {
            let readers = rows(&summary, "emitted");
            let equal = |r: &&Value| get_str(r, "result") == Some("equal");
            assert_eq!(readers.iter().filter(equal).count(), 2, "{summary:?}");
            // `a`, `b` and `main`, and `main` with `a`.
            let moved: Vec<_> = readers.iter().map(|r| get_u64(r, "moved_entities")).collect();
            assert!(moved.contains(&Some(0)) && moved.len() == 2, "{readers:?}");
        }
    }
}

/// Its value at `-O2` is computed from the text of its own name. `Free` has
/// nothing to do with it.
const SPELLED: &str = "namespace legacy {
struct Free { int v; };
__attribute__((noinline)) int spelled() {
  int n = 0;
  for (const char *p = __PRETTY_FUNCTION__; *p; ++p) n += *p == 'l';
  return n;
}
}
";
const SUM: &str = "int main() { return legacy::spelled() + legacy::Free{4}.v; }\n";

/// A judged run at `-O2`. `options` get the root; `configure` the database.
fn judged(
    root: &Path,
    main: &str,
    standard: &str,
    additional: &[(&str, &str)],
    options: &[&str],
    configure: impl FnOnce(&str) -> String,
) -> Left {
    let options = [&["--judged-control"], options].concat();
    let (code, said) = run_text(root, "20", main, "", additional, (&options, standard), |db| {
        let raw = fs::read_to_string(db).unwrap();
        let raw = raw.replace("\"-c\"", "\"-O2\", \"-c\"");
        fs::write(db, configure(&raw)).unwrap();
    });
    let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
    let summary = fs::read(root.join("summary.json")).ok();
    Left { code, said, patch, summary: summary.map(|s| json::parse(&s).unwrap()) }
}

/// The value of the source and that of the published image, at `-O2`.
fn values(root: &Path, standard: &str) -> [Option<i32>; 2] {
    [root.join("src/m.cpp"), published(root)].map(|file| {
        let mut clang = oracle::oracle().link();
        clang.arg("-O2");
        code_at(standard, root, clang, &file)
    })
}

/// The one reader that is not confirmed: what the comparison said first, how
/// many movers stay because it names them, how many more, and what it says
/// in the end.
fn price(left: &Left) -> (String, u64, u64, &str) {
    let [reader] = rows(left.summary(), "unconfirmed") else { panic!("{}", left.said) };
    let count = |key| get_u64(reader, key).unwrap();
    let text = |key| get_str(reader, key).unwrap();
    assert!(left.said.contains(&format!("not confirmed {}: ", text("main"))), "{}", left.said);
    if count("held_movers") > 0 {
        let price = count("named_movers") + count("held_movers");
        let line = format!("its price: {price} mover(s) held back, {} releases", text("release"));
        assert!(left.said.contains(&line), "{}", left.said);
    }
    (text("reason").to_owned(), count("named_movers"), count("held_movers"), text("now"))
}

/// §1 and §10: verify accepts this reader strictly, and it is compared all the
/// same and refused. The mover that the difference names stays, and the reader
/// is compared again. What the difference does not name still moves.
#[test]
fn wp713_what_a_difference_names_stays_and_the_rest_moves() {
    for standard in STANDARDS {
        let root = test_root(&format!("wp713-named-{standard}"));
        let left = judged(&root, &format!("{SPELLED}{SUM}"), standard, &[], &[], str::to_owned);
        let (reason, named, held, now) = price(&left);
        assert!(reason.contains("the operand 3 became 2"), "{reason}");
        let [reader] = rows(left.summary(), "unconfirmed") else { unreachable!() };
        assert_eq!(get_str(reader, "verify"), Some("verified"), "{reader:?}");
        assert_eq!((named, held, now, left.code), (1, 0, "equal", 0), "{}", left.said);
        assert!(left.patch.contains("+int main() { return legacy::spelled() + acme::Free{4}.v; }"));
        assert_eq!(values(&root, standard), [Some(7); 2], "{}", left.patch);
    }
}

/// §10: a reader that is refused again after that keeps all that it reads
/// back, and so does one whose reason names nothing. Both have their price.
#[test]
fn wp713_a_reader_that_stays_unconfirmed_has_its_price() {
    use std::os::unix::fs::PermissionsExt;
    // The order at start-up changes too, and names no unit.
    let order = "
inline int n = 7;
template <class T> struct S { static int v; };
template <class T> int S<T>::v = (n = sizeof(T) == 4 ? 50 : 7);
template <class T, class U> struct second { using type = U; };
template <class T> struct K { char c[&S<typename second<T, long>::type>::v ? 1 : 2]; };
int hit(...);
namespace acme { int hit(const K<int> &); }
";
    let uses = "
int q = sizeof(hit(legacy::Free{}));
int *a = &S<int>::v;
int *b = &S<long>::v;
int z = sizeof(K<int>);
int main() { return n + legacy::spelled(); }
";
    for standard in STANDARDS {
        let root = test_root(&format!("wp713-again-{standard}"));
        let main = format!("#include \"dep/dep.h\"\n{SPELLED}{uses}");
        let left = judged(&root, &main, standard, &[("dep/dep.h", order)], &[], str::to_owned);
        let (reason, named, held, now) = price(&left);
        assert!(reason.contains("the operand 3 became 2"), "{reason}");
        assert_eq!((named, held, now, left.code), (1, 1, "unchanged", 0), "{}", left.said);
        assert_eq!(left.patch, "");
    }
    let root = test_root("wp713-no-answer");
    let program = root.join("c++");
    let clang = oracle::oracle().as_command_word().display().to_string();
    let text = format!(
        "#!/bin/sh\ncase \"$*\" in *' -S '*) echo 'error: out of luck' >&2; exit 1;; esac\n\
         exec {clang} \"$@\"\n"
    );
    fs::write(&program, text).unwrap();
    fs::set_permissions(&program, fs::Permissions::from_mode(0o755)).unwrap();
    let named = format!("{clang}={}", program.display());
    let main = format!("{SPELLED}{SUM}");
    let left = judged(&root, &main, "c++20", &[], &["--compiler", &named], str::to_owned);
    let (reason, named, held, now) = price(&left);
    assert!(reason.contains("out of luck"), "{reason}");
    assert_eq!((named, held, now, left.code), (0, 2, "unchanged", 0), "{}", left.said);
}

/// §10: one stay for the units that a difference names. `both` is equal while
/// `spelled` and `mark` move together. After the stay of `spelled` it differs,
/// and is not a second such stay: then all that the reader reads stays.
#[test]
fn wp713_what_a_second_difference_names_does_not_stay_alone() {
    let both = "
template <auto F> int letters() {
  int n = 0;
  for (const char *p = __PRETTY_FUNCTION__; *p; ++p) n += *p == 'l';
  return n;
}
namespace legacy {
int mark() { return 0; }
__attribute__((noinline)) int both() { return letters<&spelled>() - letters<&mark>(); }
}
int main() { return legacy::spelled() + legacy::both() + legacy::Free{4}.v; }
";
    for standard in STANDARDS {
        let root = test_root(&format!("wp713-second-{standard}"));
        let left = judged(&root, &format!("{SPELLED}{both}"), standard, &[], &[], str::to_owned);
        let (reason, named, held, now) = price(&left);
        assert!(reason.contains("the operand 3 became 2"), "{reason}");
        assert_eq!((named, now, left.code), (1, "unchanged", 0), "{}", left.said);
        assert!(held > 1, "{}", left.said);
        assert_eq!(left.patch, "");
    }
}

/// §1 and §9: no edit reaches `r.cpp` by the front end's list, and its own
/// compiler does not take the command, so it does not say what it reads. That
/// refuses the reader. Nothing can stay for it, and the run names it, the
/// reason and the option.
#[test]
fn wp713_a_command_that_its_compiler_does_not_take_is_named() {
    let other = [("r.cpp", "int r() { return 1; }\n")];
    let unknown = |db: &Path| {
        let raw = fs::read_to_string(db).unwrap();
        let (head, own) = raw.split_at(raw.find("r.cpp").unwrap());
        // The front end knows this option, and Clang 19 does not.
        let own = own.replacen("\"-c\"", "\"-std=c++26\", \"-freflection\", \"-c\"", 1);
        fs::write(db, format!("{head}{own}")).unwrap();
    };
    for standard in STANDARDS {
        for mode in LADDERS {
            let run = |tag: &str, release: bool| {
                let root = test_root(&format!("wp713-command-{tag}-{standard}{mode}"));
                let file = root.join("src/r.cpp").display().to_string();
                let option = format!("--publish-unconfirmed={file}");
                let options = if release { vec![mode, &option] } else { vec![mode] };
                let (code, said) =
                    run_text(&root, "20", RIGHT, "", &other, (&options, standard), unknown);
                let patch = fs::read_to_string(root.join("final.patch")).unwrap_or_default();
                (code, said, patch, file, option)
            };
            let (_, said, patch, file, option) = run("alone", false);
            assert_eq!(patch, "", "{said}");
            let line = said.lines().find(|l| l.starts_with(&format!("not confirmed {file}: ")));
            let line = line.unwrap_or_else(|| panic!("{said}"));
            assert!(line.contains("the files the compiler reads: does not compile: "), "{line}");
            let end = format!("; nothing is published, {option} publishes it as it is");
            assert!(line.contains("-freflection") && line.ends_with(&end), "{line}");
            let (code, said, patch, file, _) = run("released", true);
            assert_eq!(code, 5, "{said}");
            assert!(patch.starts_with(&format!("NOT CONFIRMED: 1 commands, {file}\n")), "{patch}");
            assert!(patch.contains("+namespace acme { struct E"), "{patch}");
        }
    }
}

/// §8: the option publishes one reader that is not confirmed, and the output,
/// the summary and the patch say so. KNOWN WRONG by that option: 7 -> 6. The
/// exit status is its own, also if commands were not compiled.
#[test]
fn wp713_one_reader_is_published_unconfirmed_by_its_name() {
    let main = format!("{SPELLED}{SUM}");
    let clang = oracle::oracle().as_command_word().display().to_string();
    let other = [("other.cpp", "namespace legacy { int other() { return 0; } }\n")];
    let absent = |raw: &str| {
        let at = raw.find("other.cpp").map_or(0, |at| raw[at..].find(&clang).unwrap() + at);
        format!("{}{ABSENT}{}", &raw[..at], &raw[at + clang.len()..])
    };
    let allowed = format!("--allow-not-compiled={ABSENT}");
    for standard in STANDARDS {
        let root = test_root(&format!("wp713-released-{standard}"));
        let file = root.join("src/m.cpp").display().to_string();
        let release = format!("--publish-unconfirmed={file}");
        let left = judged(&root, &main, standard, &other, &[&release, &allowed], absent);
        let line = format!("NOT CONFIRMED: 1 commands, {file}");
        let lines = format!("{line}\nNOT COMPILED: 1 commands, {ABSENT}\n");
        assert_eq!(left.code, 5, "{}", left.said);
        assert!(left.patch.starts_with(&lines) && left.said.contains(&lines), "{}", left.said);
        let summary = left.summary();
        assert_eq!(rows(summary, "not_confirmed"), [Value::Str(line)], "{summary:?}");
        let results: BTreeSet<_> =
            rows(summary, "emitted").iter().filter_map(|r| get_str(r, "result")).collect();
        assert_eq!(results, BTreeSet::from(["not compiled", "not confirmed"]), "{summary:?}");
    }
    // It is one reader and no pattern.
    let twice = |raw: &str| {
        let one = raw.trim().trim_start_matches('[').trim_end_matches(']').trim();
        format!("[{one},\n{}]\n", one.replace("\"-c\"", "\"-DNDEBUG\", \"-c\""))
    };
    let run = |tag: &str, reader: &dyn Fn(&Path) -> String| {
        let root = test_root(&format!("wp713-released-{tag}"));
        let release = format!("--publish-unconfirmed={}", reader(&root));
        let left = judged(&root, &main, "c++20", &[], &[&release], twice);
        assert_eq!((left.code, left.patch.as_str()), (3, ""), "{}", left.said);
        left.said
    };
    let said = run("none", &|_| "m.cpp".into());
    assert!(said.contains("no command of this run compiles `m.cpp`"), "{said}");
    let said = run("two", &|root| root.join("src/m.cpp").display().to_string());
    assert!(said.contains("2 commands compile `") && said.contains("name one of "), "{said}");
}

/// Where g++ takes the other `which` in the image without a message.
const OTHER: &str = "namespace acme { namespace { typedef int S; } }\n";
const WHICH: &str = "namespace legacy {
namespace v1 { struct S { int v; }; int moved(); }
using namespace v1;
}
char (&which(legacy::v1::S *))[7];
char (&which(void *))[50];
";

/// §3: g++ writes the label of an `asm` as it stands, here with characters that
/// the comparison writes around the text of a constant. Such a label would look
/// like one text before and after the move, and the image that returns 50 and
/// not 7 would pass. Two texts that differ are refused if one has such a
/// character, and KNOWN LOSS: also where the image is right. One that the
/// comparison does not write is a character like any other.
#[test]
fn wp713_a_label_that_looks_like_a_string_constant_is_refused() {
    let main = format!(
        "{WHICH}{}",
        r#"MOREasm(".data\n\"MARK.string \":\n.long 7, 50\n.set \"legacy::v1::S\", 0\n"
    ".set \"acme::v1::S\", 4\n.set \"END\", 0\n.text");
extern int seven asm("\"MARK.string \"+\"legacy::v1::S\"+\"END\"");
extern int fifty asm("\"MARK.string \"+\"acme::v1::S\"+\"END\"");
int main() {
  struct legacy::S *p = nullptr;
  return sizeof(which(p)) == 7 ? seven : fifty;
}
"#
    );
    for Compiler { name, path, build } in gccs("a label that looks like a string constant") {
        // The second value stands 4 bytes behind its label. On ARM a program
        // that can be loaded anywhere reaches it through a table of addresses,
        // for which the linker drops the 4.
        let fixed = move || {
            let mut build = build();
            build.args(["-fno-pie", "-no-pie"]);
            build
        };
        let compiler = Compiler { name, path, build: Box::new(fixed) };
        for standard in STANDARDS {
            for (tag, mark, end, named) in [
                ("one", "\\1", "\\2", Some("U+0001")),
                ("two", "\\2", "\\2", Some("U+0002")),
                ("three", "\\3", "\\3", None),
                ("one-three", "\\1\\3", "\\2", Some("U+0001")),
            ] {
                let main = main.replace("MARK", mark).replace("END", end);
                let moved = "int legacy::v1::moved() { return 1; }\n";
                for (image, dep, more, after) in
                    [("wrong", OTHER, "", 50), ("right", "", "", 7), ("moved", "", moved, 7)]
                {
                    let main = main.replace("MORE", more);
                    let tag = &format!("label-{tag}-{image}");
                    let program = Program { tag, dep, main: &main };
                    // KNOWN WRONG: a run without ladders has no comparison.
                    let ran = program.run(&compiler, standard, "");
                    ran.published(&compiler, standard, [7, after]);
                    for mode in LADDERS {
                        let ran = program.run(&compiler, standard, mode);
                        match named {
                            // Its two texts are the same bytes.
                            _ if image == "right" => {
                                ran.published(&compiler, standard, [7, 7]);
                            }
                            Some(named) => ran.refused_for(named),
                            None if image == "wrong" => ran.refused_for(SAID),
                            None => ran.published(&compiler, standard, [7, 7]),
                        }
                    }
                }
            }
        }
    }
}
