//! What the comparison of the emitted code adds to a ladder run
//! (`spec/landed/migrate/WP-713.md`). In the first two tests no name of the
//! image selects anything else: verify accepts it, and the ordinary mode,
//! which has no comparison, publishes it.

use std::collections::BTreeSet;

use super::built::{gcc, with_linker};
use super::wp438_judge::{run_configured, run_text};
use super::wp463_ladders::rows;
use super::wp584_compilers::{code_at, published};
use super::wp630_flipped_value::{findings_of, hand_report};
use super::*;

const LADDERS: [&str; 2] = ["--site-ladders", "--judged-control"];
const STANDARDS: [&str; 2] = ["c++20", "c++23"];
const BY_OUTCOME: &str = "verified_by_outcome";
const SAID: &str = "the compiler emits something else";
/// No program of this name exists.
const ABSENT: &str = "/nowhere/bin/clang++-19";

/// The compiler of the database and how to build with it.
pub(super) struct Compiler {
    pub name: &'static str,
    pub path: PathBuf,
    pub build: Box<dyn Fn() -> std::process::Command>,
}

fn clang() -> Compiler {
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
    let old = oracle::find_subject(&["g++-13"]).map(|gcc| of("gcc-13", gcc));
    old.into_iter().chain(gcc(what).map(|gcc| of("gcc-14", gcc))).collect()
}

/// Sets the first word of every command.
pub(super) fn compiled_by(db: &Path, compiler: &str) {
    let own = format!("[\"{}\"", oracle::oracle().as_command_word().display());
    let raw = fs::read_to_string(db).unwrap();
    assert!(raw.contains(&own), "{raw}");
    fs::write(db, raw.replace(&own, &format!("[\"{compiler}\""))).unwrap();
}

struct Program<'a> {
    tag: &'a str,
    dep: &'a str,
    main: &'a str,
}

impl Program<'_> {
    /// A run whose database names `compiler`. `mode` is empty for the
    /// ordinary mode.
    fn run(&self, compiler: &Compiler, standard: &str, mode: &str) -> Ran {
        self.run_with(compiler, standard, mode, &[])
    }

    /// The same with `flags` in the command.
    fn run_with(&self, compiler: &Compiler, standard: &str, mode: &str, flags: &[&str]) -> Ran {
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

struct Ran {
    at: String,
    root: case_scratch::Scratch,
    summary: Value,
    patch: String,
    said: String,
}

impl Ran {
    /// The program is published, and returns `values` before and after.
    fn published(&self, compiler: &Compiler, standard: &str, values: [i32; 2]) {
        let at = format!("{}, built by {}", self.at, compiler.name);
        assert_eq!(get_str(&self.summary, "stop_reason"), Some("refusal_free"), "{at}");
        assert!(self.patch.contains("namespace acme"), "{at}: {}", self.patch);
        let files = [self.root.join("src/m.cpp"), published(&self.root)];
        for (file, value) in files.iter().zip(values) {
            let code = code_at(standard, &self.root, (compiler.build)(), file);
            assert_eq!(code, Some(value), "{at}: {}", file.display());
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

/// §3: the text that a macro makes of its argument gets shorter by the move
/// and goes to the pool of short strings, where g++ puts the constants before
/// and after it. So g++ does not come back to that pool, and does not write
/// its short form as it does in the source. The code is the same.
#[test]
fn wp713_a_text_that_changes_its_pool_is_published() {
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
    for compiler in gccs("the pools of short and of long strings") {
        for standard in ["c++17", "c++20", "c++23"] {
            for flags in [&["-O2"][..], &["-O2", "-ffunction-sections"]] {
                for mode in LADDERS {
                    let ran = program.run_with(&compiler, standard, mode, flags);
                    ran.published(&compiler, standard, [7, 7]);
                    let [reader] = rows(&ran.summary, "emitted") else { panic!("{}", ran.said) };
                    assert_eq!(get_str(reader, "result"), Some("equal"), "{}", ran.at);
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

/// §3: with `-fPIC` g++ orders the stack slots in which it keeps the addresses
/// of `v0` to `v8` by their names. The slots are compared by their use, so the
/// image is published. They are not read on another machine than x86-64.
#[test]
fn wp713_stack_slots_in_the_order_of_names_are_the_same() {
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
                if cfg!(not(target_arch = "x86_64")) {
                    ran.refused_holding(mode, "verified", 9);
                    continue;
                }
                ran.published(&compiler, standard, [7, 7]);
                let again = ran.summary.get("emitted_again").unwrap();
                assert_eq!(get_u64(again, "commands"), Some(1), "{}", ran.at);
                let output = fs::read_to_string(ran.root.join("stdout")).unwrap();
                assert!(output.contains("names of stack slots: 1 command(s)"), "{output}");
                let [reader] = rows(&ran.summary, "emitted") else { panic!("{}", ran.said) };
                assert_eq!(get_str(reader, "result"), Some("equal"), "{}", ran.at);
            }
        }
    }
}

/// §3: the program above with a wrong twin. With the `typedef` of the header
/// g++ reads the class as an `int` in the image and takes the other `which`
/// without a message, so `f` uses `v8` before `v7` at one of two places. The two
/// texts differ in slots alone, and their names show that they are not the same
/// ones at every use. Without the `typedef` the image is right.
#[cfg(target_arch = "x86_64")]
#[test]
fn wp713_a_wrong_image_with_other_stack_slots_is_refused() {
    let main = "namespace legacy {
namespace v1 { struct S { int v; }; }
using namespace v1;
int v0 = 7, v1x, v2, v3, v4, v5, v6, v7 = 1, v8 = 2;
}
char (&which(legacy::v1::S *))[7];
char (&which(void *))[50];
int sum = 0;
__attribute__((noipa)) void use(int *at) { sum = (sum * 3 + *at) % 101; }
__attribute__((noipa)) bool more() { return sum != 0; }
void f() {
  if (more()) {
    use(&legacy::v0); use(&legacy::v1x); use(&legacy::v2); use(&legacy::v3); use(&legacy::v4);
    use(&legacy::v5); use(&legacy::v6); use(&legacy::v7); use(&legacy::v8);
  }
  use(&legacy::v0); use(&legacy::v1x); use(&legacy::v2); use(&legacy::v3); use(&legacy::v4);
  use(&legacy::v5); use(&legacy::v6);
  struct legacy::S *p = nullptr;
  if constexpr (sizeof(which(p)) == 7) {
    use(&legacy::v7); use(&legacy::v8);
  } else {
    use(&legacy::v8); use(&legacy::v7);
  }
}
int main() { f(); return sum; }
";
    let flags = ["-O2", "-fPIC"];
    let wrong = "namespace acme { namespace { typedef int S; } }\n";
    let [right, wrong] =
        [("slots-right", ""), ("slots-wrong", wrong)].map(|(tag, dep)| Program { tag, dep, main });
    for compiler in gccs("a wrong image with other stack slots") {
        for standard in ["c++17", "c++20", "c++23"] {
            if !depends_on_the_name(&compiler, standard, main) {
                eprintln!("skipped: {} orders the slots alike in {standard}", compiler.name);
                continue;
            }
            for mode in LADDERS {
                let ran = [&right, &wrong]
                    .map(|program| program.run_with(&compiler, standard, mode, &flags));
                for ran in &ran {
                    let again = ran.summary.get("emitted_again").unwrap();
                    assert_eq!(get_u64(again, "compiles"), Some(2), "{}", ran.at);
                }
                let [right, wrong] = ran;
                right.published(&compiler, standard, [78, 78]);
                wrong.refused_holding(mode, "verified", 10);
                let [reader] = rows(&wrong.summary, "unconfirmed") else { unreachable!() };
                let why = get_str(reader, "reason").unwrap();
                assert!(why.contains("it uses another place on the stack"), "{}: {why}", wrong.at);
            }
            // KNOWN WRONG: a run without ladders has no comparison.
            let ran = wrong.run_with(&compiler, standard, "", &flags);
            ran.published(&compiler, standard, [78, 80]);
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
                // Verify refuses it. It does not get as far as the compiler.
                assert!(rows(&ran.summary, "unconfirmed").is_empty(), "{}", ran.said);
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

/// §1: a hole of verify that the comparison closes. The generic lambda stays
/// and its caller moves. Clang then finds the other `operator!=` for the
/// range-based `for`, which stops one element early: 7 becomes 3. No record
/// shows it, and verify accepts the reader strictly. GCC keeps 7, so with GCC
/// in the database the same image is right and is published.
#[test]
fn wp713_a_range_for_that_only_clang_reads_otherwise_is_refused() {
    let dep = "#pragma once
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
    let main = "namespace legacy {
inline constexpr auto sum = [](const auto &q) { int s = 0; for (int v : q) s += v; return s; };
int run() { return sum(other::R()); }
}
int main() { return legacy::run(); }
";
    let program = Program { tag: "range-for", dep, main };
    let gccs = gccs("a range-based for in a lambda that stays");
    for standard in ["c++17", "c++20", "c++23"] {
        for mode in LADDERS {
            let ran = program.run(&clang(), standard, mode);
            ran.refused(mode, "verified");
            let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}", ran.said) };
            let first = get_str(reader, "first").unwrap();
            let named = first.contains("legacy::sum::{lambda") && first.contains("operator()");
            assert!(named, "{}: {first}", ran.at);
            for gcc in &gccs {
                program.run(gcc, standard, mode).published(gcc, standard, [7, 7]);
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
                for call in [" which(acme::v1::S*)` became `", " which(void*)`"] {
                    assert!(why.contains(call), "{}: {why}", ran.at);
                }
            }
            // KNOWN WRONG: a run without ladders has no comparison.
            program.run(&compiler, standard, "").published(&compiler, standard, [7, 50]);
        }
    }
}

/// §2, a limit: clang writes the kind of the `auto` parameter into the name of
/// `h`, which `c++filt` does not read. `h` moves, and `k`, which the name
/// holds shortened, stays. So this right image is refused by name with
/// clang, and published with g++.
#[test]
fn wp713_known_loss_a_symbol_that_the_demangler_does_not_read() {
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
            let ran = program.run(compiler, standard, "--judged-control");
            let at = &ran.at;
            if compiler.name == "clang" {
                assert_eq!(ran.patch, "", "{at}");
                let [reader] = rows(&ran.summary, "unconfirmed") else { panic!("{}", ran.said) };
                let why = get_str(reader, "reason").unwrap();
                let first = get_str(reader, "first").unwrap();
                assert!(why.contains("the entity map does not tell whether it moved"), "{why}");
                assert!(first.starts_with("_ZN6legacy1hITnDa"), "{at}: {first}");
            } else {
                ran.published(compiler, standard, [7, 7]);
                assert!(ran.patch.contains("inline int k()"), "{at}: {}", ran.patch);
            }
        }
    }
}

const RIGHT: &str = "namespace legacy { struct E { int v; }; }
int main() { return legacy::E{7}.v; }
";

/// What a run left behind: its exit code, output, patch and summary.
struct Left {
    code: i32,
    said: String,
    patch: String,
    summary: Option<Value>,
}

impl Left {
    fn summary(&self) -> &Value {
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
fn failing(dir: &Path) -> PathBuf {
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
        assert!(reason.contains("the initialisers run in another order"), "{reason}");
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

/// §3: g++ writes the label of an `asm` as it stands. With the marks of the
/// comparison in them two labels looked like one string constant before and
/// after the move, and the image that returns 50 instead of 7 was published. Two
/// texts that differ are refused if one has such a character, and KNOWN LOSS:
/// also where the image is right. The right twin has one text for both.
#[test]
fn wp713_a_label_that_looks_like_a_string_constant_is_refused() {
    let main = format!(
        "{WHICH}{}",
        r#"MOREasm(".data\n\"MARK.string \":\n.long 7, 50\n.set \"legacy::v1::S\", 0\n"
    ".set \"acme::v1::S\", 4\n.set \"\2\", 0\n.text");
extern int seven asm("\"MARK.string \"+\"legacy::v1::S\"+\"\2\"");
extern int fifty asm("\"MARK.string \"+\"acme::v1::S\"+\"\2\"");
int main() {
  struct legacy::S *p = nullptr;
  return sizeof(which(p)) == 7 ? seven : fifty;
}
"#
    );
    for compiler in gccs("a label that looks like a string constant") {
        for standard in STANDARDS {
            for (tag, mark) in [("one", "\\1"), ("two", "\\1\\3")] {
                let main = main.replace("MARK", mark);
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
                        if image == "right" {
                            ran.published(&compiler, standard, [7, 7]);
                        } else {
                            ran.refused_for("U+0001");
                        }
                    }
                }
            }
        }
    }
}

/// §3: `at` is the element 7 of `row` in the source and the element 50, a zero,
/// in the image. The character of the stack slots in the label of `row` hid it,
/// and the image was published. The right twin has one text for both.
#[test]
fn wp713_a_label_with_a_mark_hides_no_difference() {
    let main = format!(
        "{WHICH}{}",
        r#"struct Row { int of[60]; };
extern Row row asm("\"MARKrow\"");
Row row = {{0, 0, 0, 0, 0, 0, 0, 7}};
int f() {
  struct legacy::S *p = nullptr;
  static int *const volatile at = row.of + sizeof(which(p));
  return *at;
}
int main() { return f(); }
"#
    );
    for compiler in gccs("a mark in a label") {
        for (mark, said) in
            [("", SAID), ("\\1", "U+0001"), ("\\2", "U+0002"), ("\\3", "U+0003"), ("\\4", "U+0004")]
        {
            let main = main.replace("MARK", mark);
            for (image, dep) in [("wrong", OTHER), ("right", "")] {
                let tag = &format!("mark{}-{image}", mark.replace('\\', ""));
                let program = Program { tag, dep, main: &main };
                if image == "wrong" {
                    // KNOWN WRONG: a run without ladders has no comparison.
                    program.run(&compiler, "c++20", "").published(&compiler, "c++20", [7, 0]);
                }
                for mode in LADDERS {
                    let ran = program.run(&compiler, "c++20", mode);
                    if image == "wrong" {
                        ran.refused_for(said);
                    } else {
                        ran.published(&compiler, "c++20", [7, 7]);
                    }
                }
            }
        }
    }
}
